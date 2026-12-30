// SPDX-License-Identifier: GPL-3.0-or-later
//! Almacén en disco de listas descargadas y sus metadatos.
//!
//! Cada lista se guarda como dos archivos dentro del directorio del almacén:
//! `<id>.txt` (contenido) y `<id>.json` (metadatos [`ListMeta`]). Las escrituras son
//! atómicas (archivo temporal + `rename` con reemplazo) y las lecturas verifican la
//! integridad (tamaño y SHA-256) para ignorar entradas corruptas.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::catalog::{internal_list_text, INTERNAL_ID};

/// Segundos transcurridos desde la época Unix (1970-01-01T00:00:00Z).
///
/// Si el reloj del sistema es anterior a la época, devuelve `0` en lugar de entrar en pánico.
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// SHA-256 de `bytes` en hexadecimal minúscula (64 caracteres).
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Comprueba que `id` sea un identificador de lista seguro como nombre de archivo.
///
/// Válidos: entre 1 y 128 caracteres ASCII, empezando por letra o dígito y formados
/// solo por letras ASCII, dígitos, `-`, `_` y `.`. Se rechazan barras, `..` inicial,
/// espacios y cualquier carácter no ASCII, de modo que un `id` nunca puede escapar del
/// directorio del almacén.
pub fn is_valid_list_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return false;
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Metadatos de una lista descargada (se serializan como `<id>.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListMeta {
    /// Identificador de la lista (mismo que en el catálogo).
    pub id: String,
    /// URL de la que se descargó; `None` para la lista interna.
    pub url: Option<String>,
    /// Momento de la descarga en segundos Unix (`0` para la lista interna empaquetada).
    pub fetched_at_unix: u64,
    /// SHA-256 (hex minúscula) del texto guardado.
    pub sha256: String,
    /// Tamaño en bytes del texto guardado (UTF-8).
    pub bytes: usize,
    /// Cabecera HTTP `ETag` si el servidor la envió (reservado; véase [`crate::Fetcher`]).
    #[serde(default)]
    pub etag: Option<String>,
    /// Cabecera HTTP `Last-Modified` si el servidor la envió (reservado; véase [`crate::Fetcher`]).
    #[serde(default)]
    pub last_modified: Option<String>,
}

/// Instantánea completa de una lista: metadatos + texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListSnapshot {
    /// Metadatos asociados al texto.
    pub meta: ListMeta,
    /// Contenido de la lista.
    pub text: String,
}

/// Almacén en disco de listas y metadatos.
///
/// La lista interna (`kuruf-internal`) nunca se guarda en disco: [`ListStore::snapshot`]
/// la devuelve siempre desde el binario con unos metadatos sintéticos.
#[derive(Clone, Debug)]
pub struct ListStore {
    dir: PathBuf,
}

static INTERNAL_SNAPSHOT: OnceLock<ListSnapshot> = OnceLock::new();
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl ListStore {
    /// Crea un almacén sobre `dir` (el directorio no se crea hasta el primer `save`).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Directorio raíz del almacén.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn meta_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn text_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.txt"))
    }

    fn temp_path(&self, id: &str, ext: &str) -> PathBuf {
        let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        self.dir
            .join(format!(".{id}.{}.{n}.{ext}.tmp", std::process::id()))
    }

    /// Devuelve la instantánea de `id` si está en caché y es íntegra.
    ///
    /// - Para `kuruf-internal` devuelve **siempre** la lista interna empaquetada con
    ///   metadatos sintéticos (`url: None`, `fetched_at_unix: 0`, `sha256` y `bytes`
    ///   reales, `etag`/`last_modified: None`), aunque no exista nada en disco.
    /// - Para el resto: lee `<id>.json` y `<id>.txt`, exige que `meta.id == id`, que
    ///   `meta.bytes == texto.len()` y que `meta.sha256` coincida con el SHA-256 del
    ///   archivo. Cualquier fallo (id inválido, archivos ausentes, JSON corrupto,
    ///   hash/tamaño incoherentes, texto no UTF-8) devuelve `None` sin entrar en pánico.
    pub fn snapshot(&self, id: &str) -> Option<ListSnapshot> {
        if id == INTERNAL_ID {
            return Some(internal_snapshot());
        }
        if !is_valid_list_id(id) {
            return None;
        }
        let meta = read_meta(&self.meta_path(id))?;
        if meta.id != id {
            return None;
        }
        let bytes = fs::read(self.text_path(id)).ok()?;
        if !meta_matches(&meta, &bytes) {
            return None;
        }
        let text = String::from_utf8(bytes).ok()?;
        Some(ListSnapshot { meta, text })
    }

    /// Guarda una instantánea de forma atómica (temporales + `rename`).
    ///
    /// Crea el directorio si no existe. Antes de escribir valida que:
    /// - `meta.id` es un identificador válido y no es `kuruf-internal` (la lista interna
    ///   es de solo lectura y no se persiste);
    /// - `meta.bytes` y `meta.sha256` coinciden con `snapshot.text` (si no, devuelve
    ///   [`io::ErrorKind::InvalidInput`]).
    ///
    /// Si ya existía una instantánea con ese id se reemplaza. En Windows, si `rename`
    /// no logra reemplazar el destino, se borra el archivo anterior y se reintenta.
    pub fn save(&self, snapshot: &ListSnapshot) -> io::Result<()> {
        let meta = &snapshot.meta;
        if meta.id == INTERNAL_ID {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "la lista interna no se guarda en disco",
            ));
        }
        if !is_valid_list_id(&meta.id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("identificador de lista no válido: {:?}", meta.id),
            ));
        }
        let text_bytes = snapshot.text.as_bytes();
        if meta.bytes != text_bytes.len() || meta.sha256 != sha256_hex(text_bytes) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "metadatos incoherentes: sha256/bytes no coinciden con el texto",
            ));
        }
        let meta_json =
            serde_json::to_vec(meta).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        fs::create_dir_all(&self.dir)?;

        let text_tmp = self.temp_path(&meta.id, "txt");
        let meta_tmp = self.temp_path(&meta.id, "json");
        let meta_path = self.meta_path(&meta.id);
        let text_path = self.text_path(&meta.id);

        let write_result = (|| -> io::Result<()> {
            write_synced(&text_tmp, text_bytes)?;
            write_synced(&meta_tmp, &meta_json)?;
            // Primero el texto y después los metadatos: si algo falla entre medias,
            // la instantánea anterior deja de validar (hash viejo) y `snapshot`
            // devuelve None en lugar de servir contenido a medias.
            replace_file(&text_tmp, &text_path)?;
            replace_file(&meta_tmp, &meta_path)?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&text_tmp);
            let _ = fs::remove_file(&meta_tmp);
        }
        write_result
    }

    /// Elimina la lista `id` de la caché (texto y metadatos).
    ///
    /// - `kuruf-internal`: no hace nada y devuelve `Ok(())` (no se puede borrar).
    /// - Id no válido: [`io::ErrorKind::InvalidInput`].
    /// - Si no existe: `Ok(())`.
    pub fn remove(&self, id: &str) -> io::Result<()> {
        if id == INTERNAL_ID {
            return Ok(());
        }
        if !is_valid_list_id(id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("identificador de lista no válido: {id:?}"),
            ));
        }
        remove_if_exists(&self.meta_path(id))?;
        remove_if_exists(&self.text_path(id))?;
        Ok(())
    }

    /// Metadatos de todas las listas en caché íntegras, ordenados por `id`.
    ///
    /// Lee el directorio y valida cada par `<id>.json` + `<id>.txt` (id coherente, texto
    /// UTF-8, tamaño y SHA-256). Los archivos corruptos, temporales o huérfanos se
    /// ignoran. No incluye la lista interna.
    pub fn metas(&self) -> Vec<ListMeta> {
        let mut out = Vec::new();
        let Ok(read_dir) = fs::read_dir(&self.dir) else {
            return out;
        };
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem == INTERNAL_ID || !is_valid_list_id(stem) {
                continue;
            }
            let Some(meta) = read_meta(&path) else {
                continue;
            };
            if meta.id != stem {
                continue;
            }
            let Ok(bytes) = fs::read(self.text_path(stem)) else {
                continue;
            };
            if !meta_matches(&meta, &bytes) || std::str::from_utf8(&bytes).is_err() {
                continue;
            }
            out.push(meta);
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Identificadores de las listas en caché íntegras, ordenados alfabéticamente.
    ///
    /// Equivale a los `id` de [`ListStore::metas`]; no incluye `kuruf-internal`.
    pub fn cached_ids(&self) -> Vec<String> {
        self.metas().into_iter().map(|m| m.id).collect()
    }
}

/// Instantánea sintética de la lista interna (se construye una sola vez).
fn internal_snapshot() -> ListSnapshot {
    INTERNAL_SNAPSHOT
        .get_or_init(|| {
            let text = internal_list_text();
            ListSnapshot {
                meta: ListMeta {
                    id: INTERNAL_ID.to_owned(),
                    url: None,
                    fetched_at_unix: 0,
                    sha256: sha256_hex(text.as_bytes()),
                    bytes: text.len(),
                    etag: None,
                    last_modified: None,
                },
                text: text.to_owned(),
            }
        })
        .clone()
}

fn read_meta(path: &Path) -> Option<ListMeta> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice::<ListMeta>(&bytes).ok()
}

fn meta_matches(meta: &ListMeta, bytes: &[u8]) -> bool {
    meta.bytes == bytes.len() && meta.sha256 == sha256_hex(bytes)
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Renombra `tmp` sobre `dest`; si `rename` falla (p. ej. Windows sin reemplazo),
/// borra `dest` y reintenta.
fn replace_file(tmp: &Path, dest: &Path) -> io::Result<()> {
    match fs::rename(tmp, dest) {
        Ok(()) => Ok(()),
        Err(first) => {
            match fs::remove_file(dest) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Err(first),
            }
            fs::rename(tmp, dest).map_err(|_| first)
        }
    }
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kuruf-lists-test-{}-{}-{tag}-{n}",
            std::process::id(),
            now_unix()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear dir temporal");
        dir
    }

    fn snapshot(id: &str, text: &str) -> ListSnapshot {
        let bytes = text.as_bytes();
        ListSnapshot {
            meta: ListMeta {
                id: id.to_owned(),
                url: Some(format!("https://example.org/{id}.txt")),
                fetched_at_unix: 1_700_000_000,
                sha256: sha256_hex(bytes),
                bytes: bytes.len(),
                etag: None,
                last_modified: None,
            },
            text: text.to_owned(),
        }
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"The quick brown fox jumps over the lazy dog"),
            "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        );
        assert_eq!(sha256_hex(b"abc").len(), 64);
        assert!(sha256_hex(b"abc")
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    #[test]
    fn now_unix_is_plausible() {
        let t = now_unix();
        // Posterior a 2024-01-01 y anterior a 2100.
        assert!(t > 1_704_067_200, "now_unix demasiado pequeño: {t}");
        assert!(t < 4_102_444_800, "now_unix demasiado grande: {t}");
    }

    #[test]
    fn valid_ids() {
        assert!(is_valid_list_id("easylist"));
        assert!(is_valid_list_id("ublock-quick-fixes"));
        assert!(is_valid_list_id("mi_lista.1"));
        assert!(is_valid_list_id("A1"));
        assert!(!is_valid_list_id(""));
        assert!(!is_valid_list_id("."));
        assert!(!is_valid_list_id(".."));
        assert!(!is_valid_list_id("../escape"));
        assert!(!is_valid_list_id("a/b"));
        assert!(!is_valid_list_id("a\\b"));
        assert!(!is_valid_list_id("C:evil"));
        assert!(!is_valid_list_id(".hidden"));
        assert!(!is_valid_list_id("-flag"));
        assert!(!is_valid_list_id("con espacio"));
        assert!(!is_valid_list_id("ñandú"));
        assert!(!is_valid_list_id(&"a".repeat(129)));
    }

    #[test]
    fn internal_snapshot_is_always_available() {
        let dir = temp_dir("internal");
        let store = ListStore::new(&dir);
        assert_eq!(store.dir(), dir.as_path());
        let snap = store.snapshot(INTERNAL_ID).expect("lista interna");
        assert_eq!(snap.text, internal_list_text());
        assert_eq!(snap.meta.id, INTERNAL_ID);
        assert_eq!(snap.meta.url, None);
        assert_eq!(snap.meta.fetched_at_unix, 0);
        assert_eq!(snap.meta.bytes, snap.text.len());
        assert_eq!(snap.meta.sha256, sha256_hex(snap.text.as_bytes()));
        assert_eq!(snap.meta.etag, None);
        assert_eq!(snap.meta.last_modified, None);
        // Aunque el directorio ni siquiera exista.
        let missing = ListStore::new(dir.join("no-existe"));
        assert_eq!(missing.snapshot(INTERNAL_ID), Some(snap));
    }

    #[test]
    fn save_snapshot_remove_roundtrip() {
        let dir = temp_dir("roundtrip");
        let store = ListStore::new(dir.join("sub").join("cache"));
        assert!(!store.dir().exists());

        let snap = snapshot("easylist", "[Adblock Plus 2.0]\n||ads.example^\n");
        store.save(&snap).expect("guardar");
        assert!(store.dir().exists());

        let loaded = store.snapshot("easylist").expect("cargar");
        assert_eq!(loaded, snap);

        assert_eq!(store.cached_ids(), vec!["easylist".to_owned()]);
        assert_eq!(store.metas(), vec![snap.meta.clone()]);

        // No deben quedar temporales.
        let leftovers: Vec<_> = fs::read_dir(store.dir())
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("tmp"))
            .collect();
        assert!(leftovers.is_empty(), "quedaron temporales: {leftovers:?}");

        store.remove("easylist").expect("borrar");
        assert!(store.snapshot("easylist").is_none());
        assert!(store.cached_ids().is_empty());
        // Borrar dos veces no es un error.
        store.remove("easylist").expect("borrar de nuevo");
        // Metadatos no deberían quedar tras remove.
        assert!(!store.dir().join("easylist.json").exists());
        assert!(!store.dir().join("easylist.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn double_save_replaces_previous_snapshot() {
        let dir = temp_dir("double-save");
        let store = ListStore::new(&dir);
        let first = snapshot("pgl", "primera versión\n");
        let second = snapshot("pgl", "segunda versión, más larga\n");
        store.save(&first).unwrap();
        assert_eq!(store.snapshot("pgl"), Some(first.clone()));
        store.save(&second).unwrap();
        assert_eq!(store.snapshot("pgl"), Some(second.clone()));
        assert_eq!(store.metas().len(), 1);
        assert_eq!(store.metas()[0], second.meta);
        // No quedan temporales de ninguna de las dos escrituras.
        let leftovers = fs::read_dir(store.dir())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .count();
        assert_eq!(leftovers, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshot_detects_corruption() {
        let dir = temp_dir("corrupt");
        let store = ListStore::new(&dir);
        let snap = snapshot("easyprivacy", "contenido original\n");
        store.save(&snap).unwrap();

        // Texto manipulado (mismo tamaño, distinto contenido).
        fs::write(dir.join("easyprivacy.txt"), "contenido ORIGINAL\n").unwrap();
        assert!(store.snapshot("easyprivacy").is_none());
        assert!(store.cached_ids().is_empty());

        // Restauramos y rompemos los metadatos (JSON inválido).
        store.save(&snap).unwrap();
        fs::write(dir.join("easyprivacy.json"), b"{ esto no es json").unwrap();
        assert!(store.snapshot("easyprivacy").is_none());
        assert!(store.metas().is_empty());

        // Meta con id cambiado respecto al nombre del archivo.
        let mut other = snap.clone();
        other.meta.id = "otra".to_owned();
        fs::write(
            dir.join("easyprivacy.json"),
            serde_json::to_vec(&other.meta).unwrap(),
        )
        .unwrap();
        assert!(store.snapshot("easyprivacy").is_none());
        assert!(store.metas().is_empty());

        // Texto ausente.
        store.save(&snap).unwrap();
        fs::remove_file(dir.join("easyprivacy.txt")).unwrap();
        assert!(store.snapshot("easyprivacy").is_none());
        assert!(store.cached_ids().is_empty());

        // Texto no UTF-8 pero con hash coherente -> no es una instantánea válida.
        let bad = ListSnapshot {
            meta: ListMeta {
                id: "binaria".to_owned(),
                url: None,
                fetched_at_unix: 5,
                sha256: sha256_hex(&[0xff, 0xfe, 0x00]),
                bytes: 3,
                etag: None,
                last_modified: None,
            },
            text: String::new(),
        };
        fs::write(dir.join("binaria.txt"), [0xffu8, 0xfe, 0x00]).unwrap();
        fs::write(
            dir.join("binaria.json"),
            serde_json::to_vec(&bad.meta).unwrap(),
        )
        .unwrap();
        assert!(store.snapshot("binaria").is_none());
        assert!(!store.cached_ids().iter().any(|i| i == "binaria"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_ids_are_rejected() {
        let dir = temp_dir("invalid");
        let store = ListStore::new(&dir);
        for id in ["", "../evil", "a/b", "a\\b", ".oculto", "con espacio", "ñ"] {
            assert!(store.snapshot(id).is_none(), "snapshot aceptó {id:?}");
            assert!(store.remove(id).is_err(), "remove aceptó {id:?}");
            let mut snap = snapshot("ok", "x");
            snap.meta.id = id.to_owned();
            assert!(store.save(&snap).is_err(), "save aceptó {id:?}");
        }
        // Nada se escribió fuera del directorio ni dentro.
        assert!(fs::read_dir(&dir).unwrap().next().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_rejects_inconsistent_metadata_and_internal() {
        let dir = temp_dir("inconsistent");
        let store = ListStore::new(&dir);

        // sha256 incorrecto.
        let mut bad = snapshot("x", "hola");
        bad.meta.sha256 = sha256_hex(b"otra cosa");
        assert_eq!(
            store.save(&bad).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );

        // bytes incorrectos.
        let mut bad = snapshot("x", "hola");
        bad.meta.bytes = 5;
        assert_eq!(
            store.save(&bad).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );

        // id interno -> no se guarda en disco.
        let mut internal = snapshot(INTERNAL_ID, "falsa");
        internal.meta.url = None;
        assert_eq!(
            store.save(&internal).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(store.snapshot(INTERNAL_ID).is_some());
        assert_eq!(
            store.snapshot(INTERNAL_ID).unwrap().text,
            internal_list_text()
        );
        // remove del interno es no-op.
        store.remove(INTERNAL_ID).unwrap();
        assert!(store.snapshot(INTERNAL_ID).is_some());
        // No se creó el directorio ni archivos.
        assert!(!dir.join("x.txt").exists());
        assert!(!dir.join(format!("{INTERNAL_ID}.txt")).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn metas_ignores_corrupt_and_foreign_files_and_sorts() {
        let dir = temp_dir("metas");
        let store = ListStore::new(&dir);
        store.save(&snapshot("zeta", "z\n")).unwrap();
        store.save(&snapshot("alfa", "a\n")).unwrap();
        store.save(&snapshot("media", "m\n")).unwrap();

        // Archivos basura que no deben aparecer.
        fs::write(dir.join("basura.json"), b"{}").unwrap();
        fs::write(dir.join("basura.txt"), b"x").unwrap();
        fs::write(dir.join("roto.json"), b"no-json").unwrap();
        fs::write(dir.join("solo.txt"), b"huerfano").unwrap();
        let mut corrupt = snapshot("corrupta", "buena\n");
        corrupt.meta.sha256 = sha256_hex(b"mala");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("corrupta.txt"), b"buena\n").unwrap();
        fs::write(
            dir.join("corrupta.json"),
            serde_json::to_vec(&corrupt.meta).unwrap(),
        )
        .unwrap();

        let ids = store.cached_ids();
        assert_eq!(
            ids,
            vec!["alfa".to_owned(), "media".to_owned(), "zeta".to_owned()]
        );
        let metas = store.metas();
        assert_eq!(
            metas.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["alfa", "media", "zeta"]
        );
        for m in &metas {
            assert_eq!(store.snapshot(&m.id).unwrap().meta, *m);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn metas_on_missing_directory_is_empty() {
        let dir = temp_dir("missing").join("no-existe");
        let store = ListStore::new(dir);
        assert!(store.metas().is_empty());
        assert!(store.cached_ids().is_empty());
    }

    #[test]
    fn legacy_meta_json_without_etag_fields_is_readable() {
        let dir = temp_dir("legacy");
        let store = ListStore::new(&dir);
        let text = "regla\n";
        let json = format!(
            r#"{{"id":"legacy","url":null,"fetched_at_unix":7,"sha256":"{}","bytes":{}}}"#,
            sha256_hex(text.as_bytes()),
            text.len()
        );
        fs::write(dir.join("legacy.json"), json).unwrap();
        fs::write(dir.join("legacy.txt"), text).unwrap();
        let snap = store
            .snapshot("legacy")
            .expect("meta sin etag/last_modified");
        assert_eq!(snap.meta.etag, None);
        assert_eq!(snap.meta.last_modified, None);
        assert_eq!(snap.text, text);
        let _ = fs::remove_dir_all(&dir);
    }
}
