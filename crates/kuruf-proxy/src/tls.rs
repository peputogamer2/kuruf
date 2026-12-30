// SPDX-License-Identifier: GPL-3.0-or-later
//! Configuración TLS de rustls para el proxy: servidor MITM (certificado hoja por
//! host, ALPN `http/1.1`) y cliente hacia los orígenes (raíces Mozilla + raíces extra
//! para tests, validación estricta de certificado y nombre, SNI = host).

use std::sync::Arc;

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{ClientConfig, RootCertStore, ServerConfig};

use crate::ca::LeafCert;
use crate::ProxyError;

/// Instala el proveedor criptográfico `ring` de rustls como predeterminado del proceso.
///
/// Es idempotente: si ya hay otro proveedor instalado (o `ring` ya lo está) no hace nada.
#[allow(deprecated)] // `ring::default_provider` está marcado deprecado en rustls 0.23.48+ por el post-cuántico, pero es el proveedor pedido y probado aquí.
pub fn install_crypto_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    // Se usa el proveedor explícitamente para no depender del estado global.
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Construye la configuración de servidor TLS para el MITM con el certificado hoja dado.
///
/// Solo anuncia ALPN `http/1.1` (el proxy sirve HTTP/1.1 dentro del túnel).
pub fn server_config(leaf: &LeafCert) -> Result<Arc<ServerConfig>, ProxyError> {
    let cert = CertificateDer::from(leaf.cert_der.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf.key_der.clone()));
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| ProxyError::Tls(format!("versiones TLS no disponibles: {e}")))?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .map_err(|e| ProxyError::Tls(format!("certificado hoja inválido para rustls: {e}")))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Construye la configuración de cliente TLS hacia orígenes HTTPS.
///
/// Confía en las raíces Mozilla de `webpki-roots` más las raíces extra indicadas (solo
/// para tests offline con orígenes TLS locales). Valida certificado y nombre; SNI se fija
/// por conexión con [`server_name`].
pub fn client_config(
    extra_roots: &[CertificateDer<'static>],
) -> Result<Arc<ClientConfig>, ProxyError> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    for cert in extra_roots {
        roots
            .add(cert.clone())
            .map_err(|e| ProxyError::Tls(format!("raíz TLS extra inválida: {e}")))?;
    }
    let mut config = ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| ProxyError::Tls(format!("versiones TLS no disponibles: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Convierte un host (DNS o IP) en `ServerName` para SNI / validación de nombre.
pub fn server_name(host: &str) -> Result<ServerName<'static>, ProxyError> {
    ServerName::try_from(host.to_string())
        .map_err(|e| ProxyError::Tls(format!("nombre de servidor inválido ({host}): {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_names_and_client_config_work() {
        assert!(server_name("example.com").is_ok());
        assert!(server_name("127.0.0.1").is_ok());
        assert!(server_name("::1").is_ok());
        assert!(server_name("").is_err());
        let cfg = client_config(&[]).expect("config de cliente con raíces Mozilla");
        assert_eq!(cfg.alpn_protocols, vec![b"http/1.1".to_vec()]);
        // Una raíz extra basura se rechaza sin pánico.
        let bad = CertificateDer::from(vec![0u8, 1, 2, 3]);
        assert!(client_config(&[bad]).is_err());
    }
}
