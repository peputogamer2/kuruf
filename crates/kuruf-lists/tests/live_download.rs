// SPDX-License-Identifier: GPL-3.0-or-later
//! Prueba manual de descarga real de todo el catálogo base.
//!
//! Está marcada `#[ignore]` para que `cargo test -p kuruf-lists` siga siendo offline.
//! Ejecutar con:
//!
//! ```text
//! cargo test -p kuruf-lists --test live_download -- --ignored --nocapture
//! ```

use kuruf_lists::{update_lists, Catalog, Fetcher, ListStore, INTERNAL_ID};

#[test]
#[ignore = "requiere acceso a Internet"]
fn download_all_builtin_lists_live() {
    let dir = std::env::temp_dir().join(format!("kuruf-lists-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = ListStore::new(&dir);
    let catalog = Catalog::builtin();
    // Todas las entradas del catálogo (incluida `ublock-annoyances`, desactivada por
    // defecto) para verificar en vivo cada URL publicada.
    let ids: Vec<String> = catalog.entries().iter().map(|e| e.id.clone()).collect();

    let fetcher = Fetcher {
        timeout_secs: 120,
        ..Fetcher::new()
    };
    let started = std::time::Instant::now();
    let report = update_lists(catalog, &store, &fetcher, &ids);
    println!(
        "descarga de {} listas en {:.1} s",
        ids.len(),
        started.elapsed().as_secs_f64()
    );
    for id in &report.updated {
        let snap = store
            .snapshot(id)
            .expect("la lista recién guardada debe cargar");
        println!(
            "  OK  {id:<22} {:>9} bytes  sha256={}…  primeras líneas: {:?}",
            snap.meta.bytes,
            &snap.meta.sha256[..16],
            snap.text.lines().next().unwrap_or("")
        );
        assert!(snap.meta.bytes > 100, "{id} parece vacía");
        // Las listas de uBlock Origin empiezan por comentario `!`; el resto por cabecera.
        assert!(
            snap.text.starts_with("! ") || snap.text.starts_with("[Adblock Plus"),
            "{id} no parece una lista de filtros"
        );
    }
    for id in &report.skipped {
        println!("  --  {id} (omitida)");
    }
    assert_eq!(report.skipped, vec![INTERNAL_ID.to_owned()]);
    assert!(report.failed.is_empty(), "fallos: {:?}", report.failed);
    assert_eq!(report.updated.len(), ids.len() - 1);
    // Todo lo descargado se puede volver a listar desde disco.
    let cached = store.cached_ids();
    for id in &report.updated {
        assert!(cached.contains(id), "{id} no aparece en cached_ids()");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
