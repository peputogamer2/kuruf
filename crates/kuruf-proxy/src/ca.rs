// SPDX-License-Identifier: GPL-3.0-or-later
//! Autoridad certificadora local de Kürüf y emisión de certificados hoja por host.
//!
//! - [`ensure_ca`] crea (o carga y valida) `ca.pem` + `ca.key` en `ca_dir`. La CA es
//!   ECDSA P-256 autofirmada, `CN=Kuruf Local CA`, con `BasicConstraints CA` sin
//!   restricciones, `keyCertSign` / `cRLSign` / `digitalSignature` y ~10 años de validez.
//! - [`CertAuthority`] firma certificados hoja ECDSA P-256 por host (SAN DNS o IP, CN =
//!   host, `serverAuth`, 30 días) y los reutiliza en memoria.
//!
//! ## Huella SPKI
//!
//! `spki_sha256_base64` es SHA-256 en base64 estándar del SubjectPublicKeyInfo **completo**
//! (la secuencia DER `SEQUENCE { AlgorithmIdentifier, BIT STRING }`, con su cabecera),
//! que es lo que espera `--ignore-certificate-errors-spki-list` de Chromium. Se extrae
//! del DER del certificado con [`spki_der_from_cert_der`], un recorrido DER mínimo sin
//! dependencias externas; los tests lo contrastan con `x509-parser` y con la
//! construcción manual del SPKI de P-256 a partir de la clave pública cruda.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose, PKCS_ECDSA_P256_SHA256,
};
use rustls::pki_types::CertificateDer;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};

use crate::inject::normalize_host;
use crate::{CaInfo, ProxyError};

const CA_CERT_FILE: &str = "ca.pem";
const CA_KEY_FILE: &str = "ca.key";
const CA_COMMON_NAME: &str = "Kuruf Local CA";
const CA_VALIDITY_DAYS: i64 = 3650;
const LEAF_VALIDITY_DAYS: i64 = 30;
const LEAF_RENEW_BEFORE_DAYS: i64 = 2;

/// Garantiza que exista una CA local válida en `ca_dir` y devuelve su información.
///
/// - Si no existe ninguno de los dos archivos, genera la CA y escribe `ca.pem`
///   (certificado PEM) y `ca.key` (clave privada PKCS#8 PEM).
/// - Si ambos existen, los carga y valida (PEM válido, `BasicConstraints CA`, no
///   caducada, y que la clave privada corresponda al certificado). En ese caso devuelve
///   exactamente el mismo certificado (idempotente).
/// - Si solo existe uno de los dos, o están corruptos/no emparejados, devuelve
///   [`ProxyError::Cert`] sin sobrescribirlos (para no invalidar una CA que el usuario
///   ya tenga instalada en su almacén de confianza).
///
/// La clave privada se escribe con permisos por defecto del sistema (en Windows no se
/// restringe la ACL; ver limitaciones en el reporte del agente).
pub fn ensure_ca(ca_dir: &Path) -> Result<CaInfo, ProxyError> {
    fs::create_dir_all(ca_dir).map_err(ProxyError::Io)?;
    let cert_path = ca_dir.join(CA_CERT_FILE);
    let key_path = ca_dir.join(CA_KEY_FILE);
    match (cert_path.exists(), key_path.exists()) {
        (true, true) => {
            let cert_pem = fs::read_to_string(&cert_path).map_err(ProxyError::Io)?;
            let key_pem = fs::read_to_string(&key_path).map_err(ProxyError::Io)?;
            let der = validate_ca_pair(&cert_pem, &key_pem)?;
            build_info(cert_path, key_path, cert_pem, &der)
        }
        (false, false) => {
            let (cert_pem, key_pem) = generate_ca()?;
            let der = cert_der_from_pem(&cert_pem)?;
            write_atomic(&cert_path, &cert_pem)?;
            write_atomic(&key_path, &key_pem)?;
            build_info(cert_path, key_path, cert_pem, &der)
        }
        (true, false) => Err(ProxyError::Cert(format!(
            "CA incompleta en {}: existe {CA_CERT_FILE} pero falta {CA_KEY_FILE}; restaura la pareja o borra el archivo para generar una CA nueva",
            ca_dir.display()
        ))),
        (false, true) => Err(ProxyError::Cert(format!(
            "CA incompleta en {}: existe {CA_KEY_FILE} pero falta {CA_CERT_FILE}; restaura la pareja o borra el archivo para generar una CA nueva",
            ca_dir.display()
        ))),
    }
}

fn cert_error(e: impl std::fmt::Display) -> ProxyError {
    ProxyError::Cert(format!("no se pudo generar la CA local: {e}"))
}

fn generate_ca() -> Result<(String, String), ProxyError> {
    let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
        .map_err(|e| cert_error(format!("clave ECDSA P-256: {e}")))?;
    let now = OffsetDateTime::now_utc();
    let mut params = CertificateParams::new(Vec::<String>::new())
        .map_err(|e| cert_error(format!("parámetros: {e}")))?;
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, CA_COMMON_NAME);
    dn.push(DnType::OrganizationName, "Kuruf");
    params.distinguished_name = dn;
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    // Un día de margen hacia atrás por desajustes de reloj.
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(CA_VALIDITY_DAYS);
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| cert_error(format!("autofirma: {e}")))?;
    Ok((cert.pem(), key_pair.serialize_pem()))
}

fn write_atomic(path: &Path, contents: &str) -> Result<(), ProxyError> {
    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "ca".into());
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    fs::write(&tmp, contents).map_err(ProxyError::Io)?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(ProxyError::Io)?;
    Ok(())
}

/// Valida la pareja certificado/clave de la CA y devuelve el DER del certificado.
fn validate_ca_pair(cert_pem: &str, key_pem: &str) -> Result<Vec<u8>, ProxyError> {
    let der = cert_der_from_pem(cert_pem)?;
    let params = CertificateParams::from_ca_cert_pem(cert_pem)
        .map_err(|e| ProxyError::Cert(format!("certificado de CA ilegible: {e}")))?;
    if !matches!(params.is_ca, IsCa::Ca(_)) {
        return Err(ProxyError::Cert(
            "el certificado de la CA no tiene BasicConstraints CA".to_string(),
        ));
    }
    if params.not_after <= OffsetDateTime::now_utc() {
        return Err(ProxyError::Cert(
            "la CA local ha caducado; borra ca.pem y ca.key para generar una nueva".to_string(),
        ));
    }
    let key = KeyPair::from_pem(key_pem)
        .map_err(|e| ProxyError::Cert(format!("clave privada de la CA ilegible: {e}")))?;
    let spki = spki_der_from_cert_der(&der)
        .ok_or_else(|| ProxyError::Cert("no se pudo extraer el SPKI de la CA".to_string()))?;
    if spki != key.public_key_der().as_slice() {
        return Err(ProxyError::Cert(
            "la clave privada no corresponde al certificado de la CA".to_string(),
        ));
    }
    Ok(der)
}

fn build_info(
    cert_path: PathBuf,
    key_path: PathBuf,
    cert_pem: String,
    der: &[u8],
) -> Result<CaInfo, ProxyError> {
    let fingerprint_sha256 = hex::encode(Sha256::digest(der));
    let spki = spki_der_from_cert_der(der)
        .ok_or_else(|| ProxyError::Cert("no se pudo extraer el SPKI de la CA".to_string()))?;
    let spki_sha256_base64 = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(spki));
    Ok(CaInfo {
        cert_path,
        key_path,
        cert_pem,
        fingerprint_sha256,
        spki_sha256_base64,
    })
}

/// Extrae el DER del primer certificado de un texto PEM.
fn cert_der_from_pem(cert_pem: &str) -> Result<Vec<u8>, ProxyError> {
    let mut cursor = cert_pem.as_bytes();
    let mut certs = rustls_pemfile::certs(&mut cursor);
    let first = certs.next().ok_or_else(|| {
        ProxyError::Cert("el archivo ca.pem no contiene ningún certificado PEM".to_string())
    })?;
    let der = first.map_err(|e| ProxyError::Cert(format!("PEM de CA inválido: {e}")))?;
    Ok(der.to_vec())
}

// ---------------------------------------------------------------------------
// Parseo DER mínimo para extraer el SubjectPublicKeyInfo
// ---------------------------------------------------------------------------

struct DerTlv<'a> {
    tag: u8,
    /// TLV completo (etiqueta + longitud + contenido).
    full: &'a [u8],
    /// Solo el contenido.
    content: &'a [u8],
}

/// Lee un TLV DER de longitud definida (rechaza forma indefinida y longitudes enormes).
fn read_tlv(input: &[u8]) -> Option<(DerTlv<'_>, &[u8])> {
    let tag = *input.first()?;
    if tag & 0x1f == 0x1f {
        return None; // etiquetas de número alto: no aparecen en la ruta que seguimos
    }
    let len_byte = *input.get(1)?;
    let (len, header_len) = if len_byte < 0x80 {
        (len_byte as usize, 2usize)
    } else {
        let n = (len_byte & 0x7f) as usize;
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | (*input.get(2 + i)? as usize);
        }
        (len, 2 + n)
    };
    let end = header_len.checked_add(len)?;
    if end > input.len() {
        return None;
    }
    let tlv = DerTlv {
        tag,
        full: &input[..end],
        content: &input[header_len..end],
    };
    Some((tlv, &input[end..]))
}

/// Extrae los bytes DER completos del SubjectPublicKeyInfo de un certificado X.509.
///
/// `Certificate ::= SEQUENCE { tbsCertificate, signatureAlgorithm, signatureValue }` y
/// `TBSCertificate ::= SEQUENCE { [0] version OPT, serialNumber, signature, issuer,
/// validity, subject, subjectPublicKeyInfo, ... }`. Devuelve el TLV completo del SPKI
/// (sin el BIT STRING interno), o `None` si el DER no tiene la forma esperada.
pub fn spki_der_from_cert_der(cert_der: &[u8]) -> Option<&[u8]> {
    let (cert, rest) = read_tlv(cert_der)?;
    if cert.tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (tbs, _) = read_tlv(cert.content)?;
    if tbs.tag != 0x30 {
        return None;
    }
    let (first, mut rest) = read_tlv(tbs.content)?;
    // Si hay version [0] EXPLICIT, `first` ya la consumió y `rest` apunta a serialNumber;
    // quedan 5 campos antes del SPKI. Sin version, `first` es serialNumber y quedan 4.
    let skip_after_first = if first.tag == 0xa0 { 5 } else { 4 };
    for _ in 0..skip_after_first {
        let (_item, after) = read_tlv(rest)?;
        rest = after;
    }
    let (spki, _) = read_tlv(rest)?;
    if spki.tag != 0x30 {
        return None;
    }
    Some(spki.full)
}

// ---------------------------------------------------------------------------
// Autoridad certificadora en memoria
// ---------------------------------------------------------------------------

/// Certificado hoja emitido para un host, con su clave privada PKCS#8 DER.
#[derive(Debug)]
pub(crate) struct LeafCert {
    pub(crate) cert_der: CertificateDer<'static>,
    pub(crate) key_der: Vec<u8>,
    not_after: OffsetDateTime,
}

/// CA cargada en memoria: firma y cachea certificados hoja por host.
pub(crate) struct CertAuthority {
    issuer: Certificate,
    issuer_key: KeyPair,
    cache: Mutex<HashMap<String, Arc<LeafCert>>>,
}

impl CertAuthority {
    /// Carga la CA desde los archivos indicados por `info` y la valida.
    pub(crate) fn load(info: &CaInfo) -> Result<Self, ProxyError> {
        let cert_pem = fs::read_to_string(&info.cert_path).map_err(ProxyError::Io)?;
        let key_pem = fs::read_to_string(&info.key_path).map_err(ProxyError::Io)?;
        Self::from_pem(&cert_pem, &key_pem)
    }

    /// Construye la CA a partir de los PEM ya leídos (sin tocar disco).
    pub(crate) fn from_pem(cert_pem: &str, key_pem: &str) -> Result<Self, ProxyError> {
        validate_ca_pair(cert_pem, key_pem)?;
        let params = CertificateParams::from_ca_cert_pem(cert_pem)
            .map_err(|e| ProxyError::Cert(format!("certificado de CA ilegible: {e}")))?;
        let issuer_key = KeyPair::from_pem(key_pem)
            .map_err(|e| ProxyError::Cert(format!("clave privada de la CA ilegible: {e}")))?;
        // Reconstruye un emisor en memoria con el mismo sujeto, método de KeyIdentifier y
        // clave. No se persiste ni se sirve por TLS: solo aporta DN/AKI/clave al firmar.
        let issuer = params.self_signed(&issuer_key).map_err(|e| {
            ProxyError::Cert(format!("no se pudo preparar el emisor de la CA: {e}"))
        })?;
        Ok(Self {
            issuer,
            issuer_key,
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// Devuelve el certificado hoja para `host` (DNS o IP), reutilizándolo desde la caché.
    ///
    /// Si el certificado en caché está a menos de 2 días de caducar se reemite.
    pub(crate) fn leaf_for(&self, host: &str) -> Result<Arc<LeafCert>, ProxyError> {
        let key = normalize_host(host);
        if key.is_empty() {
            return Err(ProxyError::Cert(
                "host vacío para el certificado hoja".to_string(),
            ));
        }
        if let Ok(cache) = self.cache.lock() {
            if let Some(leaf) = cache.get(&key) {
                if leaf.not_after - OffsetDateTime::now_utc()
                    > Duration::days(LEAF_RENEW_BEFORE_DAYS)
                {
                    return Ok(leaf.clone());
                }
            }
        }
        let leaf = Arc::new(self.issue(&key)?);
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(key, leaf.clone());
        }
        Ok(leaf)
    }

    fn issue(&self, host: &str) -> Result<LeafCert, ProxyError> {
        let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(|e| {
            ProxyError::Cert(format!(
                "no se pudo generar la clave del certificado hoja: {e}"
            ))
        })?;
        // `CertificateParams::new` usa IP SAN si `host` es una IP y DNS SAN si no.
        let mut params = CertificateParams::new(vec![host.to_string()]).map_err(|e| {
            ProxyError::Cert(format!("host inválido para certificado hoja ({host}): {e}"))
        })?;
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, host);
        params.distinguished_name = dn;
        params.is_ca = IsCa::NoCa;
        params.use_authority_key_identifier_extension = true;
        params.key_usages = vec![
            KeyUsagePurpose::DigitalSignature,
            KeyUsagePurpose::KeyEncipherment,
        ];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        let now = OffsetDateTime::now_utc();
        params.not_before = now - Duration::days(1);
        let not_after = now + Duration::days(LEAF_VALIDITY_DAYS);
        params.not_after = not_after;
        let cert = params
            .signed_by(&key_pair, &self.issuer, &self.issuer_key)
            .map_err(|e| ProxyError::Cert(format!("no se pudo firmar el certificado hoja: {e}")))?;
        Ok(LeafCert {
            cert_der: cert.der().clone(),
            key_der: key_pair.serialize_der(),
            not_after,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use x509_parser::extensions::{GeneralName, ParsedExtension};
    use x509_parser::prelude::FromDer;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("kuruf-proxy-ca-{}-{tag}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear dir temporal");
        dir
    }

    #[test]
    fn ensure_ca_creates_files_and_is_idempotent() {
        let dir = temp_dir("idem");
        let first = ensure_ca(&dir).expect("crear CA");
        assert!(first.cert_path.is_file());
        assert!(first.key_path.is_file());
        assert_eq!(first.cert_path, dir.join("ca.pem"));
        assert_eq!(first.key_path, dir.join("ca.key"));
        assert!(first.cert_pem.contains("-----BEGIN CERTIFICATE-----"));
        let key_pem = fs::read_to_string(&first.key_path).unwrap();
        assert!(key_pem.contains("-----BEGIN PRIVATE KEY-----"));
        assert_eq!(
            fs::read_to_string(&first.cert_path).unwrap(),
            first.cert_pem
        );

        // Recargar: mismo certificado, misma huella, sin reescribir.
        let second = ensure_ca(&dir).expect("recargar CA");
        assert_eq!(second.cert_pem, first.cert_pem);
        assert_eq!(second.fingerprint_sha256, first.fingerprint_sha256);
        assert_eq!(second.spki_sha256_base64, first.spki_sha256_base64);
        assert_eq!(
            fs::read_to_string(&second.cert_path).unwrap(),
            first.cert_pem
        );
        assert_eq!(fs::read_to_string(&second.key_path).unwrap(), key_pem);

        // La CA es ECDSA P-256, autofirmada, CN=Kuruf Local CA, con BasicConstraints CA y
        // los KeyUsage pedidos.
        let der = cert_der_from_pem(&first.cert_pem).unwrap();
        let (_, cert) = x509_parser::certificate::X509Certificate::from_der(&der).unwrap();
        assert_eq!(cert.subject().to_string(), "CN=Kuruf Local CA, O=Kuruf");
        assert_eq!(cert.issuer().to_string(), cert.subject().to_string());
        assert!(cert.verify_signature(None).is_ok());
        let bc = cert.basic_constraints().unwrap().expect("BasicConstraints");
        assert!(bc.value.ca);
        let ku = cert.key_usage().unwrap().expect("KeyUsage");
        assert!(ku.value.key_cert_sign());
        assert!(ku.value.crl_sign());
        assert!(ku.value.digital_signature());
        let spki_alg = cert
            .tbs_certificate
            .subject_pki
            .algorithm
            .algorithm
            .to_id_string();
        assert_eq!(spki_alg, "1.2.840.10045.2.1"); // id-ecPublicKey
        let curve = cert
            .tbs_certificate
            .subject_pki
            .algorithm
            .parameters
            .as_ref()
            .unwrap();
        assert_eq!(
            curve.as_oid().unwrap().to_id_string(),
            "1.2.840.10045.3.1.7"
        ); // prime256v1
        let validity = cert.validity();
        assert!(validity.not_after.timestamp() > OffsetDateTime::now_utc().unix_timestamp());
        assert!(validity.not_before.timestamp() <= OffsetDateTime::now_utc().unix_timestamp());
        let days = (validity.not_after.timestamp() - validity.not_before.timestamp()) / 86_400;
        assert!((3648..=3651).contains(&days), "validez de {days} días");

        // CertAuthority carga la pareja sin tocar los archivos.
        let ca = CertAuthority::load(&first).expect("cargar autoridad");
        assert!(ca.leaf_for("example.test").is_ok());
        // No se han modificado los archivos al cargar ni emitir hojas.
        assert_eq!(
            fs::read_to_string(&first.cert_path).unwrap(),
            first.cert_pem
        );
        assert_eq!(fs::read_to_string(&first.key_path).unwrap(), key_pem);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fingerprint_and_spki_match_independent_computation() {
        let dir = temp_dir("fp");
        let info = ensure_ca(&dir).unwrap();
        let der = cert_der_from_pem(&info.cert_pem).unwrap();
        let (_, cert) = x509_parser::certificate::X509Certificate::from_der(&der).unwrap();

        // Huella = SHA-256 hex del DER completo.
        let expected_fp = hex::encode(Sha256::digest(&der));
        assert_eq!(info.fingerprint_sha256, expected_fp);
        assert_eq!(info.fingerprint_sha256.len(), 64);
        assert!(info
            .fingerprint_sha256
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));

        // El SPKI extraído coincide con el que expone x509-parser (`subject_pki.raw`).
        let extracted = spki_der_from_cert_der(&der).expect("SPKI");
        assert_eq!(extracted, cert.tbs_certificate.subject_pki.raw);
        let expected_spki =
            base64::engine::general_purpose::STANDARD.encode(Sha256::digest(extracted));
        assert_eq!(info.spki_sha256_base64, expected_spki);
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&info.spki_sha256_base64)
            .unwrap();
        assert_eq!(decoded.len(), 32);
        assert_eq!(decoded, Sha256::digest(extracted).to_vec());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn spki_extraction_matches_manual_p256_construction() {
        // Construye un certificado autofirmado con rcgen y compara el SPKI extraído del
        // DER con el SPKI P-256 montado a mano a partir de la clave pública cruda.
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let params = CertificateParams::new(vec!["spki.test".to_string()]).unwrap();
        let cert = params.self_signed(&key).unwrap();
        let extracted = spki_der_from_cert_der(cert.der()).expect("SPKI extraído");

        let raw_pub = key.public_key_raw();
        assert_eq!(raw_pub.len(), 65);
        let mut manual = vec![
            // SEQUENCE (0x59 = 89 bytes)
            0x30, 0x59, // AlgorithmIdentifier: SEQUENCE (0x13 = 19 bytes)
            0x30, 0x13, // OID id-ecPublicKey (1.2.840.10045.2.1)
            0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
            // OID prime256v1 (1.2.840.10045.3.1.7)
            0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07,
            // BIT STRING (0x42 = 66 bytes: 1 byte de bits sin usar + 65 de punto)
            0x03, 0x42, 0x00,
        ];
        manual.extend_from_slice(raw_pub);
        assert_eq!(extracted, manual.as_slice());
        assert_eq!(extracted, key.public_key_der().as_slice());

        // Basura / truncados → None sin pánico.
        assert!(spki_der_from_cert_der(&[]).is_none());
        assert!(spki_der_from_cert_der(&[0x30, 0x82, 0xff]).is_none());
        assert!(spki_der_from_cert_der(&manual[..manual.len() - 1]).is_none());
        assert!(spki_der_from_cert_der(&[0x31, 0x00]).is_none());
    }

    #[test]
    fn ensure_ca_rejects_incomplete_corrupt_or_mismatched_files() {
        let base = temp_dir("bad");

        // Solo ca.pem.
        let only_cert = base.join("only-cert");
        fs::create_dir_all(&only_cert).unwrap();
        let good = ensure_ca(&base.join("good")).unwrap();
        fs::copy(&good.cert_path, only_cert.join("ca.pem")).unwrap();
        assert!(matches!(ensure_ca(&only_cert), Err(ProxyError::Cert(_))));

        // Solo ca.key.
        let only_key = base.join("only-key");
        fs::create_dir_all(&only_key).unwrap();
        fs::copy(&good.key_path, only_key.join("ca.key")).unwrap();
        assert!(matches!(ensure_ca(&only_key), Err(ProxyError::Cert(_))));

        // Ambos con basura.
        let garbage = base.join("garbage");
        fs::create_dir_all(&garbage).unwrap();
        fs::write(garbage.join("ca.pem"), "no es pem").unwrap();
        fs::write(garbage.join("ca.key"), "tampoco").unwrap();
        assert!(matches!(ensure_ca(&garbage), Err(ProxyError::Cert(_))));
        // No se han sobrescrito.
        assert_eq!(
            fs::read_to_string(garbage.join("ca.pem")).unwrap(),
            "no es pem"
        );

        // Certificado de una CA con la clave de otra → error de emparejamiento.
        let other = ensure_ca(&base.join("other")).unwrap();
        let mixed = base.join("mixed");
        fs::create_dir_all(&mixed).unwrap();
        fs::copy(&good.cert_path, mixed.join("ca.pem")).unwrap();
        fs::copy(&other.key_path, mixed.join("ca.key")).unwrap();
        let err = ensure_ca(&mixed).unwrap_err();
        assert!(matches!(err, ProxyError::Cert(_)));
        assert!(err.to_string().contains("no corresponde"));

        // Un certificado hoja (NoCa) como ca.pem → no es CA.
        let not_ca = base.join("not-ca");
        fs::create_dir_all(&not_ca).unwrap();
        let leaf_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let leaf_params = CertificateParams::new(vec!["x.test".to_string()]).unwrap();
        let leaf = leaf_params.self_signed(&leaf_key).unwrap();
        fs::write(not_ca.join("ca.pem"), leaf.pem()).unwrap();
        fs::write(not_ca.join("ca.key"), leaf_key.serialize_pem()).unwrap();
        let err = ensure_ca(&not_ca).unwrap_err();
        assert!(matches!(err, ProxyError::Cert(_)));
        assert!(err.to_string().contains("BasicConstraints"));

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn leaf_certificates_for_domain_and_ip() {
        let dir = temp_dir("leaf");
        let info = ensure_ca(&dir).unwrap();
        let ca = CertAuthority::load(&info).unwrap();
        let ca_der = cert_der_from_pem(&info.cert_pem).unwrap();
        let (_, ca_x509) = x509_parser::certificate::X509Certificate::from_der(&ca_der).unwrap();

        let domain = ca.leaf_for("localhost").unwrap();
        let (_, leaf) =
            x509_parser::certificate::X509Certificate::from_der(&domain.cert_der).unwrap();
        assert_eq!(leaf.subject().to_string(), "CN=localhost");
        assert_eq!(leaf.issuer().to_string(), ca_x509.subject().to_string());
        // Firmado por la CA.
        assert!(leaf.verify_signature(Some(ca_x509.public_key())).is_ok());
        // SAN DNS.
        let san = leaf.subject_alternative_name().unwrap().expect("SAN").value;
        assert_eq!(san.general_names.len(), 1);
        assert!(matches!(
            &san.general_names[0],
            GeneralName::DNSName("localhost")
        ));
        // No es CA.
        let bc = leaf.basic_constraints().unwrap();
        assert!(bc.map(|b| !b.value.ca).unwrap_or(true));
        // EKU serverAuth.
        let eku = leaf.extended_key_usage().unwrap().expect("EKU");
        assert!(eku.value.server_auth);
        // KeyUsage digitalSignature + keyEncipherment.
        let ku = leaf.key_usage().unwrap().expect("KeyUsage");
        assert!(ku.value.digital_signature());
        assert!(ku.value.key_encipherment());
        // Validez ~30 días.
        let validity = leaf.validity();
        let days = (validity.not_after.timestamp() - validity.not_before.timestamp()) / 86_400;
        assert!((30..=32).contains(&days), "validez hoja de {days} días");
        assert!(validity.not_after.timestamp() > OffsetDateTime::now_utc().unix_timestamp());
        // AKI presente.
        assert!(leaf.extensions().iter().any(|e| matches!(
            e.parsed_extension(),
            ParsedExtension::AuthorityKeyIdentifier(_)
        )));

        // IP SAN (v4 y v6).
        let ip4 = ca.leaf_for("127.0.0.1").unwrap();
        let (_, l4) = x509_parser::certificate::X509Certificate::from_der(&ip4.cert_der).unwrap();
        assert_eq!(l4.subject().to_string(), "CN=127.0.0.1");
        let san4 = l4.subject_alternative_name().unwrap().unwrap().value;
        assert!(
            matches!(&san4.general_names[0], GeneralName::IPAddress(b) if *b == [127, 0, 0, 1])
        );
        assert!(l4.verify_signature(Some(ca_x509.public_key())).is_ok());

        let ip6 = ca.leaf_for("[::1]").unwrap();
        let (_, l6) = x509_parser::certificate::X509Certificate::from_der(&ip6.cert_der).unwrap();
        let san6 = l6.subject_alternative_name().unwrap().unwrap().value;
        assert!(
            matches!(&san6.general_names[0], GeneralName::IPAddress(b) if b.len() == 16 && b[15] == 1)
        );

        // Caché: misma entrada para el mismo host normalizado; distinta para otros hosts.
        let again = ca.leaf_for("LocalHost.").unwrap();
        assert!(Arc::ptr_eq(&domain, &again));
        let other = ca.leaf_for("example.com").unwrap();
        assert!(!Arc::ptr_eq(&domain, &other));
        let _ = ca.leaf_for("example.com").unwrap();
        assert!(ca.leaf_for("").is_err());

        // La clave PKCS#8 de la hoja es utilizable por rustls.
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(
            rustls::pki_types::PrivatePkcs8KeyDer::from(domain.key_der.clone()),
        );
        assert!(rustls::crypto::ring::sign::any_supported_type(&key).is_ok());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ca_validity_period_constants_are_sane() {
        assert_eq!(CA_VALIDITY_DAYS, 3650);
        assert_eq!(LEAF_VALIDITY_DAYS, 30);
        assert_eq!(CA_COMMON_NAME, "Kuruf Local CA");
    }
}
