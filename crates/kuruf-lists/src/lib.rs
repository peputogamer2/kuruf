// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf-lists — catálogo, descarga y caché de listas de filtros de Kürüf
//!
//! Este crate reúne todo lo necesario para gestionar las listas de filtros que consume
//! el motor de Kürüf:
//!
//! - [`Catalog`]: catálogo de listas ([`Catalog::builtin`] trae las 11 entradas base;
//!   [`Catalog::with_extra`] añade suscripciones del usuario).
//! - [`internal_list_text`]: lista interna propia (`assets/kuruf-internal.txt`),
//!   incrustada en el binario y siempre disponible.
//! - [`ListStore`]: caché en disco (`<dir>/<id>.txt` + `<dir>/<id>.json`) con escritura
//!   atómica y verificación SHA-256 al leer.
//! - [`Fetcher`]: descarga HTTP(S) con timeout y límite real de tamaño.
//! - [`update_lists`] / [`update_lists_with`]: descargan las listas pedidas, guardan la
//!   instantánea y devuelven un [`UpdateReport`]; si una descarga falla se conserva la
//!   caché anterior.
//!
//! ## Ejemplo
//!
//! ```no_run
//! use kuruf_lists::{Catalog, Fetcher, ListStore, update_lists};
//!
//! let catalog = Catalog::builtin().with_extra(&[(
//!     "mi-lista".to_string(),
//!     "Mi lista".to_string(),
//!     "https://ejemplo.org/lista.txt".to_string(),
//! )]);
//! let store = ListStore::new("datos/lists");
//! let fetcher = Fetcher::new();
//! let ids = vec!["kuruf-internal".to_string(), "easylist".to_string(), "mi-lista".to_string()];
//! let report = update_lists(&catalog, &store, &fetcher, &ids);
//! println!("actualizadas: {:?}, fallidas: {:?}", report.updated, report.failed);
//! if let Some(snap) = store.snapshot("easylist") {
//!     println!("{} bytes, sha256 {}", snap.meta.bytes, snap.meta.sha256);
//! }
//! ```
//!
//! ## Decisiones y ampliaciones respecto al contrato
//!
//! - [`ListEntry`] añade el campo `min_fetch_bytes: Option<usize>` con
//!   `#[serde(default)]`. La lista `urlhaus` mide ~39 MB y supera el `max_bytes` por
//!   defecto de 16 MiB; [`update_lists`] eleva el límite de descarga hasta ese mínimo
//!   solo para las listas que lo declaran.
//! - `ublock-annoyances` descarga `annoyances-others.txt` en lugar de `annoyances.txt`:
//!   este último solo contiene `!#include annoyances-others.txt` y el motor no expande
//!   inclusiones.
//! - `urlhaus` usa el espejo vigente `malware-filter.gitlab.io`; el espejo histórico
//!   `urlhaus-filter.pages.dev` está congelado desde octubre de 2026.
//! - [`ListStore::save`] rechaza instantáneas cuyo `sha256`/`bytes` no coincidan con el
//!   texto y no permite guardar `kuruf-internal` (es de solo lectura, siempre viene
//!   incrustada). [`ListStore::metas`] y [`cached_ids`](ListStore::cached_ids) solo
//!   listan la caché de disco y no incluyen la lista interna.
//! - `etag` y `last_modified` se guardan como `None` (la API [`Fetcher::fetch_text`]
//!   solo devuelve el cuerpo; quedan reservados para descargas condicionales futuras).
//! - [`update_lists_with`] procesa cada `id` una sola vez (los duplicados se ignoran) y
//!   no aplica `min_fetch_bytes`, que es cosa del [`Fetcher`] inyectado.

#![forbid(unsafe_code)]

mod catalog;
mod fetch;
mod store;
mod update;

pub use catalog::{internal_list_text, Catalog, ListEntry, INTERNAL_ID};
pub use fetch::{
    FetchError, Fetcher, DEFAULT_MAX_BYTES, DEFAULT_TIMEOUT_SECS, DEFAULT_USER_AGENT,
};
pub use store::{
    is_valid_list_id, now_unix, sha256_hex, ListMeta, ListSnapshot, ListStore,
};
pub use update::{update_lists, update_lists_with, UpdateReport};

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn public_types_are_send_sync() {
        assert_send_sync::<Catalog>();
        assert_send_sync::<ListEntry>();
        assert_send_sync::<ListMeta>();
        assert_send_sync::<ListSnapshot>();
        assert_send_sync::<ListStore>();
        assert_send_sync::<Fetcher>();
        assert_send_sync::<FetchError>();
        assert_send_sync::<UpdateReport>();
    }

    #[test]
    fn contract_signatures_and_static_catalog() {
        let catalog: &'static Catalog = Catalog::builtin();
        let dir = std::env::temp_dir().join(format!("kuruf-lists-sig-{}", std::process::id()));
        let store = ListStore::new(&dir);
        let fetcher = Fetcher::new();
        // La lista interna se omite sin tocar la red ni el disco.
        let report = update_lists(
            catalog,
            &store,
            &fetcher,
            &["kuruf-internal".to_owned()],
        );
        assert_eq!(report.skipped, vec!["kuruf-internal".to_owned()]);
        assert!(report.updated.is_empty() && report.failed.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
