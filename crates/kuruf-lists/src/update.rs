// SPDX-License-Identifier: GPL-3.0-or-later
//! Actualización (descarga + guardado en caché) de las listas del catálogo.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, ListEntry, INTERNAL_ID};
use crate::fetch::{FetchError, Fetcher};
use crate::store::{now_unix, sha256_hex, ListMeta, ListSnapshot, ListStore};

/// Resultado de una operación de actualización de listas.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateReport {
    /// Listas descargadas y guardadas correctamente (aunque el contenido no cambie,
    /// `fetched_at_unix` se refresca). En el orden de `ids`.
    pub updated: Vec<String>,
    /// `(id, mensaje)` de las listas que no se pudieron actualizar. Si ya había una
    /// copia en caché, se conserva intacta.
    pub failed: Vec<(String, String)>,
    /// Listas omitidas por ser internas o no tener URL.
    pub skipped: Vec<String>,
}

/// Actualiza las listas indicadas usando `fetcher` para descargarlas.
///
/// Para cada `id` (los identificadores repetidos se procesan una sola vez):
/// - Si no existe en `catalog` → `failed` con el mensaje `"lista desconocida"`.
/// - Si es la lista interna o no tiene URL → `skipped`.
/// - Si la descarga va bien → se guarda la instantánea (con `fetched_at_unix` nuevo,
///   `sha256`, `bytes`, y `etag`/`last_modified` a `None`) y el id va a `updated`.
///   Un fallo al guardar en disco va a `failed`.
/// - Si la descarga falla → `failed` con el mensaje del error, conservando la caché
///   anterior sin tocar.
///
/// Se usa una copia de `fetcher` por lista; si la entrada del catálogo define
/// `min_fetch_bytes` mayor que `fetcher.max_bytes` (caso de `urlhaus`, ~39 MB frente al
/// límite por defecto de 16 MiB), se eleva `max_bytes` hasta ese mínimo solo para esa
/// descarga. Nunca entra en pánico.
pub fn update_lists(
    catalog: &Catalog,
    store: &ListStore,
    fetcher: &Fetcher,
    ids: &[String],
) -> UpdateReport {
    let mut fetch = |url: &str| -> Result<String, FetchError> {
        // `update_lists_with` solo pasa la URL; el mínimo por lista se consulta en el
        // catálogo (si varias entradas comparten URL se toma el mayor).
        let min_bytes = catalog
            .entries()
            .iter()
            .filter(|e| e.url.as_deref() == Some(url))
            .filter_map(|e| e.min_fetch_bytes)
            .max();
        let mut per_call = fetcher.clone();
        if let Some(min_bytes) = min_bytes {
            if per_call.max_bytes < min_bytes {
                per_call.max_bytes = min_bytes;
            }
        }
        per_call.fetch_text(url)
    };
    update_lists_with(catalog, store, ids, &mut fetch)
}

/// Igual que [`update_lists`], pero con la descarga inyectada como closure.
///
/// `fetch` recibe la URL de la lista y devuelve su texto o un [`FetchError`]. Pensado
/// para tests offline y para integrar otros transportes (caché HTTP, proxy propio…).
/// No aplica `min_fetch_bytes`: el límite lo decide el closure.
pub fn update_lists_with<F>(
    catalog: &Catalog,
    store: &ListStore,
    ids: &[String],
    fetch: &mut F,
) -> UpdateReport
where
    F: FnMut(&str) -> Result<String, FetchError>,
{
    let mut fetch = |_entry: &ListEntry, url: &str| -> Result<String, FetchError> { fetch(url) };
    run_updates(catalog, store, ids, &mut fetch)
}

fn run_updates(
    catalog: &Catalog,
    store: &ListStore,
    ids: &[String],
    fetch: &mut dyn FnMut(&ListEntry, &str) -> Result<String, FetchError>,
) -> UpdateReport {
    let mut report = UpdateReport::default();
    let mut seen: HashSet<&str> = HashSet::new();

    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        let Some(entry) = catalog.entry(id) else {
            report
                .failed
                .push((id.clone(), "lista desconocida".to_owned()));
            continue;
        };
        let Some(url) = entry.url.as_deref() else {
            report.skipped.push(id.clone());
            continue;
        };
        if entry.internal || entry.id == INTERNAL_ID {
            report.skipped.push(id.clone());
            continue;
        }
        match fetch(entry, url) {
            Ok(text) => {
                let meta = ListMeta {
                    id: entry.id.clone(),
                    url: Some(url.to_owned()),
                    fetched_at_unix: now_unix(),
                    sha256: sha256_hex(text.as_bytes()),
                    bytes: text.len(),
                    // `fetch_text` solo devuelve el cuerpo; las cabeceras de validación
                    // se reservan para una futura descarga condicional.
                    etag: None,
                    last_modified: None,
                };
                let snapshot = ListSnapshot { meta, text };
                match store.save(&snapshot) {
                    Ok(()) => report.updated.push(id.clone()),
                    Err(err) => report
                        .failed
                        .push((id.clone(), format!("no se pudo guardar la lista: {err}"))),
                }
            }
            Err(err) => report.failed.push((id.clone(), err.to_string())),
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::internal_list_text;
    use crate::store::is_valid_list_id;
    use std::fs;
    use std::io::Write;
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kuruf-lists-update-{}-{}-{tag}-{n}",
            std::process::id(),
            now_unix()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir temporal");
        dir
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn success_failure_unknown_and_skipped() {
        let dir = temp_dir("mixed");
        let store = ListStore::new(&dir);
        let catalog = Catalog::builtin();
        let requested = ids(&[
            "kuruf-internal",
            "ublock-filters",
            "no-existe",
            "easylist",
            "ublock-filters", // repetido: se ignora
        ]);

        let mut calls: Vec<String> = Vec::new();
        let mut fetch = |url: &str| -> Result<String, FetchError> {
            calls.push(url.to_owned());
            if url.contains("easylist.txt") {
                Err(FetchError::Http {
                    status: 503,
                    reason: "Service Unavailable".to_owned(),
                })
            } else {
                Ok("[Adblock Plus 2.0]\n||ads.example^\n".to_owned())
            }
        };
        let report = update_lists_with(catalog, &store, &requested, &mut fetch);

        assert_eq!(report.updated, ids(&["ublock-filters"]));
        assert_eq!(report.skipped, ids(&["kuruf-internal"]));
        assert_eq!(report.failed.len(), 2);
        assert_eq!(
            report.failed[0],
            ("no-existe".to_owned(), "lista desconocida".to_owned())
        );
        assert_eq!(report.failed[1].0, "easylist");
        assert!(
            report.failed[1].1.contains("503"),
            "mensaje: {}",
            report.failed[1].1
        );
        // Solo se descargaron las dos listas con URL (no la interna, no la desconocida,
        // no el duplicado).
        assert_eq!(calls.len(), 2);
        assert!(calls[0].ends_with("/filters.txt"));
        assert!(calls[1].ends_with("/easylist.txt"));

        // La lista correcta quedó guardada y verificable.
        let snap = store.snapshot("ublock-filters").expect("guardada");
        assert_eq!(snap.text, "[Adblock Plus 2.0]\n||ads.example^\n");
        let url_expected = catalog.entry("ublock-filters").unwrap().url.clone();
        assert_eq!(snap.meta.id, "ublock-filters");
        assert_eq!(snap.meta.url, url_expected);
        assert!(snap.meta.fetched_at_unix > 1_704_067_200);
        assert_eq!(snap.meta.bytes, snap.text.len());
        assert_eq!(snap.meta.sha256, sha256_hex(snap.text.as_bytes()));
        assert_eq!(snap.meta.etag, None);
        assert_eq!(snap.meta.last_modified, None);

        // La que falló no dejó nada en caché.
        assert!(store.snapshot("easylist").is_none());
        assert_eq!(store.cached_ids(), vec!["ublock-filters".to_owned()]);
        // La interna sigue disponible.
        assert_eq!(
            store.snapshot(INTERNAL_ID).unwrap().text,
            internal_list_text()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failure_preserves_previous_cache_and_retry_refreshes_timestamp() {
        let dir = temp_dir("preserve");
        let store = ListStore::new(&dir);
        let catalog = Catalog::builtin();
        let only = ids(&["easyprivacy"]);

        let report = update_lists_with(catalog, &store, &only, &mut |_url| {
            Ok("version 1\n".to_owned())
        });
        assert_eq!(report.updated, only);
        let first = store.snapshot("easyprivacy").expect("v1");
        assert_eq!(first.text, "version 1\n");

        // Segundo intento: falla la descarga -> se conserva v1 intacta.
        let report = update_lists_with(catalog, &store, &only, &mut |_url| {
            Err(FetchError::Network("sin conexión".to_owned()))
        });
        assert!(report.updated.is_empty());
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, "easyprivacy");
        assert!(report.failed[0].1.contains("sin conexión"));
        let still = store.snapshot("easyprivacy").expect("sigue v1");
        assert_eq!(still, first);

        // Tercer intento: éxito con contenido nuevo -> se reemplaza.
        let report = update_lists_with(catalog, &store, &only, &mut |_url| {
            Ok("version 2, más larga\n".to_owned())
        });
        assert_eq!(report.updated, only);
        let second = store.snapshot("easyprivacy").expect("v2");
        assert_eq!(second.text, "version 2, más larga\n");
        assert_eq!(second.meta.sha256, sha256_hex(second.text.as_bytes()));
        assert_ne!(second.meta.sha256, first.meta.sha256);

        // Cuarto intento: mismo contenido -> se vuelve a guardar y cuenta como updated.
        let report = update_lists_with(catalog, &store, &only, &mut |_url| {
            Ok("version 2, más larga\n".to_owned())
        });
        assert_eq!(report.updated, only);
        assert_eq!(store.snapshot("easyprivacy").unwrap().text, second.text);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn entry_without_url_is_skipped_not_failed() {
        let dir = temp_dir("nourl");
        let store = ListStore::new(&dir);
        let catalog = Catalog::builtin().with_extra(&[(
            "con-url".to_owned(),
            "Con URL".to_owned(),
            "https://example.org/con-url.txt".to_owned(),
        )]);
        // Entrada sin URL y no interna añadida a mano al catálogo.
        let mut entries = catalog.entries().to_vec();
        entries.push(ListEntry {
            id: "sin-url".to_owned(),
            title: "Sin URL".to_owned(),
            description: "Entrada de prueba".to_owned(),
            url: None,
            homepage: None,
            group: "custom".to_owned(),
            license: "MIT".to_owned(),
            default_enabled: false,
            internal: false,
            min_fetch_bytes: None,
        });
        let custom = Catalog::new(entries);

        let mut called = 0usize;
        let report = update_lists_with(
            &custom,
            &store,
            &ids(&["sin-url", "con-url", "no-existe"]),
            &mut |_url| {
                called += 1;
                Ok("lista personalizada\n".to_owned())
            },
        );
        assert_eq!(called, 1);
        assert_eq!(report.skipped, ids(&["sin-url"]));
        assert_eq!(report.updated, ids(&["con-url"]));
        assert_eq!(
            report.failed,
            vec![("no-existe".to_owned(), "lista desconocida".to_owned())]
        );
        let snap = store.snapshot("con-url").expect("guardada");
        assert_eq!(
            snap.meta.url.as_deref(),
            Some("https://example.org/con-url.txt")
        );
        assert!(is_valid_list_id(&snap.meta.id));
        assert_eq!(custom.entry("con-url").unwrap().group, "custom");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_ids_produce_empty_report_without_calling_fetch() {
        let dir = temp_dir("empty");
        let store = ListStore::new(&dir);
        let mut called = false;
        let report = update_lists_with(Catalog::builtin(), &store, &[], &mut |_url| {
            called = true;
            Ok(String::new())
        });
        assert!(!called);
        assert_eq!(report, UpdateReport::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_failure_is_reported_as_failed() {
        // El "directorio" del almacén es un archivo normal: create_dir_all fallará.
        let dir = temp_dir("savefail");
        let blocker = dir.join("soy-un-archivo");
        fs::write(&blocker, b"x").unwrap();
        let store = ListStore::new(&blocker);
        let report = update_lists_with(Catalog::builtin(), &store, &ids(&["pgl"]), &mut |_url| {
            Ok("reglas\n".to_owned())
        });
        assert!(report.updated.is_empty());
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, "pgl");
        assert!(
            report.failed[0].1.contains("no se pudo guardar"),
            "mensaje: {}",
            report.failed[0].1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_serde_roundtrip() {
        let report = UpdateReport {
            updated: ids(&["a"]),
            failed: vec![("b".to_owned(), "HTTP 404 Not Found".to_owned())],
            skipped: ids(&["kuruf-internal"]),
        };
        let json = serde_json::to_string(&report).unwrap();
        let back: UpdateReport = serde_json::from_str(&json).unwrap();
        assert_eq!(back, report);
    }

    /// Sirve una única respuesta HTTP en `127.0.0.1` y devuelve `(url, handle)`.
    fn serve_once(body: &'static [u8]) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                use std::io::Read;
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}/lista.txt"), handle)
    }

    #[test]
    fn update_lists_with_real_fetcher_against_local_server() {
        let dir = temp_dir("realfetch");
        let store = ListStore::new(&dir);
        let (url, handle) = serve_once(b"[Adblock Plus 2.0]\n||local.example^\n");
        let catalog = Catalog::builtin().with_extra(&[(
            "local-test".to_owned(),
            "Lista local".to_owned(),
            url,
        )]);
        let fetcher = Fetcher {
            timeout_secs: 5,
            ..Fetcher::new()
        };
        let report = update_lists(
            &catalog,
            &store,
            &fetcher,
            &ids(&["local-test", "kuruf-internal"]),
        );
        let _ = handle.join();
        assert_eq!(report.updated, ids(&["local-test"]));
        assert_eq!(report.skipped, ids(&["kuruf-internal"]));
        assert!(report.failed.is_empty());
        let snap = store.snapshot("local-test").expect("guardada");
        assert_eq!(snap.text, "[Adblock Plus 2.0]\n||local.example^\n");
        assert_eq!(snap.meta.url, catalog.entry("local-test").unwrap().url);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_lists_respects_min_fetch_bytes_hint() {
        let body: &'static [u8] = b"0123456789abcdefghijklmnopqrstuvwxyz"; // 36 bytes
        let dir = temp_dir("hint");
        let store = ListStore::new(&dir);

        let make_entry = |id: &str, min_fetch_bytes: Option<usize>| ListEntry {
            id: id.to_owned(),
            title: id.to_owned(),
            description: "prueba".to_owned(),
            url: None,
            homepage: None,
            group: "custom".to_owned(),
            license: "MIT".to_owned(),
            default_enabled: true,
            internal: false,
            min_fetch_bytes,
        };

        let (url_a, handle_a) = serve_once(body);
        let (url_b, handle_b) = serve_once(body);
        let mut a = make_entry("con-hint", Some(64));
        a.url = Some(url_a);
        let mut b = make_entry("sin-hint", None);
        b.url = Some(url_b);
        let catalog = Catalog::new(vec![a, b]);

        // Límite pequeño a propósito: "con-hint" lo eleva a 64 y cabe; "sin-hint" falla.
        let fetcher = Fetcher {
            timeout_secs: 5,
            max_bytes: 10,
            ..Fetcher::new()
        };
        let report = update_lists(&catalog, &store, &fetcher, &ids(&["con-hint", "sin-hint"]));
        let _ = handle_a.join();
        let _ = handle_b.join();

        assert_eq!(report.updated, ids(&["con-hint"]));
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, "sin-hint");
        assert!(
            report.failed[0].1.contains("10 bytes"),
            "mensaje: {}",
            report.failed[0].1
        );
        let snap = store
            .snapshot("con-hint")
            .expect("guardada pese al límite pequeño");
        assert_eq!(snap.text.len(), 36);
        assert_eq!(snap.meta.bytes, 36);
        assert!(store.snapshot("sin-hint").is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
