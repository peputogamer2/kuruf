// SPDX-License-Identifier: GPL-3.0-or-later
//! Catálogo de listas de filtros de Kürüf.
//!
//! Contiene las 11 entradas base (la lista interna propia y diez listas públicas
//! verificadas en vivo) y permite añadir suscripciones personalizadas del usuario
//! mediante [`Catalog::with_extra`].

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::store::is_valid_list_id;

/// Identificador estable de la lista interna empaquetada con Kürüf.
pub const INTERNAL_ID: &str = "kuruf-internal";

/// Texto de la lista interna (`assets/kuruf-internal.txt`), incrustado en el binario.
pub fn internal_list_text() -> &'static str {
    include_str!("../assets/kuruf-internal.txt")
}

/// Entrada del catálogo: metadatos de una lista de filtros.
///
/// El campo `min_fetch_bytes` es una ampliación del contrato (con `#[serde(default)]`):
/// algunos catálogos (p. ej. URLhaus) superan el límite por defecto de 16 MiB de
/// [`Fetcher`](crate::Fetcher); [`update_lists`](crate::update_lists) eleva el límite
/// de descarga al menos hasta este valor para esa lista.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListEntry {
    /// Identificador estable y único (también se usa como nombre de archivo en caché).
    pub id: String,
    /// Título legible para la interfaz.
    pub title: String,
    /// Descripción legible para la interfaz.
    pub description: String,
    /// URL de descarga; `None` solo para la lista interna (o entradas sin URL).
    pub url: Option<String>,
    /// Página informativa de la lista.
    pub homepage: Option<String>,
    /// Grupo de la interfaz (`ads`, `privacy`, `security`, `fixes`, `annoyances`, `kuruf`, `custom`).
    pub group: String,
    /// Licencia o condiciones de uso de la lista.
    pub license: String,
    /// Si viene activada de fábrica.
    pub default_enabled: bool,
    /// `true` solo para la lista interna empaquetada en Kürüf.
    pub internal: bool,
    /// Límite mínimo de descarga (`max_bytes`) recomendado para esta lista.
    #[serde(default)]
    pub min_fetch_bytes: Option<usize>,
}

/// Catálogo de listas: colección ordenada de [`ListEntry`] con identificadores únicos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    entries: Vec<ListEntry>,
}

static BUILTIN: OnceLock<Catalog> = OnceLock::new();

impl Catalog {
    /// Catálogo base de Kürüf (11 entradas), inicializado una sola vez.
    ///
    /// | id | grupo | por defecto |
    /// |---|---|---|
    /// | `kuruf-internal` | kuruf | sí |
    /// | `ublock-filters` | ads | sí |
    /// | `ublock-privacy` | privacy | sí |
    /// | `ublock-badware` | security | sí |
    /// | `ublock-quick-fixes` | fixes | sí |
    /// | `ublock-unbreak` | fixes | sí |
    /// | `ublock-annoyances` | annoyances | no |
    /// | `easylist` | ads | sí |
    /// | `easyprivacy` | privacy | sí |
    /// | `pgl` | ads | sí |
    /// | `urlhaus` | security | no (~40 MB; activar con `kuruf lists enable urlhaus`) |
    ///
    /// Notas sobre las URL verificadas en vivo (30/12/2026):
    /// - `ublock-annoyances` apunta a `annoyances-others.txt` y no a `annoyances.txt`,
    ///   porque este último solo contiene la directiva `!#include annoyances-others.txt`
    ///   (437 bytes sin reglas) y el motor de Kürüf no expande `!#include`.
    /// - `urlhaus` apunta al espejo vigente de malware-filter en GitLab Pages
    ///   (`urlhaus-filter-online.txt`, ~39 MB, actualizado a diario). El antiguo espejo
    ///   `urlhaus-filter.pages.dev` está congelado (octubre de 2026) y se descartó.
    pub fn builtin() -> &'static Catalog {
        BUILTIN.get_or_init(Catalog::base)
    }

    /// Construye un catálogo a partir de entradas ya preparadas (sin validar unicidad).
    pub fn new(entries: Vec<ListEntry>) -> Catalog {
        Catalog { entries }
    }

    /// Devuelve la entrada con el identificador indicado.
    pub fn entry(&self, id: &str) -> Option<&ListEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Todas las entradas del catálogo, en orden.
    pub fn entries(&self) -> &[ListEntry] {
        &self.entries
    }

    /// Identificadores de las entradas activadas por defecto, en orden.
    pub fn default_enabled_ids(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.default_enabled)
            .map(|e| e.id.clone())
            .collect()
    }

    /// Devuelve un catálogo nuevo con las suscripciones del usuario añadidas.
    ///
    /// `extra` contiene tuplas `(id, title, url)`. Reglas:
    /// - Se recortan espacios de `id`, `title` y `url`.
    /// - Se ignora una suscripción si su `id` no es válido como identificador de lista
    ///   (ver [`is_valid_list_id`]), si coincide con `kuruf-internal`, si ya existe en
    ///   el catálogo (incluidas suscripciones anteriores del mismo `extra`) o si la URL
    ///   queda vacía. Gana siempre la primera aparición.
    /// - Las suscripciones añadidas quedan activadas por defecto (`default_enabled = true`),
    ///   con grupo `custom`, sin página propia y con licencia `"No especificada"`.
    /// - Si `title` está vacío se usa el propio `id` como título.
    ///
    /// El catálogo original no se modifica.
    pub fn with_extra(&self, extra: &[(String, String, String)]) -> Catalog {
        let mut entries = self.entries.clone();
        for (raw_id, raw_title, raw_url) in extra {
            let id = raw_id.trim();
            let url = raw_url.trim();
            if url.is_empty() || id == INTERNAL_ID || !is_valid_list_id(id) {
                continue;
            }
            if entries.iter().any(|e| e.id == id) {
                continue;
            }
            let title = raw_title.trim();
            entries.push(ListEntry {
                id: id.to_owned(),
                title: if title.is_empty() {
                    id.to_owned()
                } else {
                    title.to_owned()
                },
                description: "Suscripción personalizada del usuario.".to_owned(),
                url: Some(url.to_owned()),
                homepage: None,
                group: "custom".to_owned(),
                license: "No especificada".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            });
        }
        Catalog { entries }
    }

    fn base() -> Catalog {
        const UASSETS_HOME: &str = "https://github.com/uBlockOrigin/uAssets";
        const UASSETS_FILTERS: &str = "https://ublockorigin.github.io/uAssets/filters";

        let entries = vec![
            ListEntry {
                id: INTERNAL_ID.to_owned(),
                title: "Kürüf — Lista interna".to_owned(),
                description: "Lista propia de Kürüf: bloquea telemetría, analítica y publicidad muy conocidos, oculta contenedores de anuncios habituales y limpia parámetros de seguimiento (UTM, fbclid, gclid…).".to_owned(),
                url: None,
                homepage: Some("https://github.com/peputogamer2/kuruf".to_owned()),
                group: "kuruf".to_owned(),
                license: "GPL-3.0-or-later".to_owned(),
                default_enabled: true,
                internal: true,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "ublock-filters".to_owned(),
                title: "uBlock filters — Anuncios".to_owned(),
                description: "Filtros optimizados para uBlock Origin que complementan EasyList en el bloqueo de anuncios.".to_owned(),
                url: Some(format!("{UASSETS_FILTERS}/filters.txt")),
                homepage: Some(UASSETS_HOME.to_owned()),
                group: "ads".to_owned(),
                license: "GPL-3.0".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "ublock-privacy".to_owned(),
                title: "uBlock filters — Privacidad".to_owned(),
                description: "Filtros de privacidad de uBlock Origin: rastreadores, analítica, balizas y otros intentos de perfilado.".to_owned(),
                url: Some(format!("{UASSETS_FILTERS}/privacy.txt")),
                homepage: Some(UASSETS_HOME.to_owned()),
                group: "privacy".to_owned(),
                license: "GPL-3.0".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "ublock-badware".to_owned(),
                title: "uBlock filters — Riesgo de malware".to_owned(),
                description: "Protección de uBlock Origin frente a sitios de riesgo: malware, adware y estafas de soporte técnico.".to_owned(),
                url: Some(format!("{UASSETS_FILTERS}/badware.txt")),
                homepage: Some(UASSETS_HOME.to_owned()),
                group: "security".to_owned(),
                license: "GPL-3.0".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "ublock-quick-fixes".to_owned(),
                title: "uBlock filters — Correcciones rápidas".to_owned(),
                description: "Correcciones urgentes y temporales de uBlock Origin para sitios que se rompen o cambian con frecuencia; se actualiza cada pocas horas.".to_owned(),
                url: Some(format!("{UASSETS_FILTERS}/quick-fixes.txt")),
                homepage: Some(UASSETS_HOME.to_owned()),
                group: "fixes".to_owned(),
                license: "GPL-3.0".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "ublock-unbreak".to_owned(),
                title: "uBlock filters — Desbloqueo de sitios".to_owned(),
                description: "Reglas de uBlock Origin para desbloquear sitios que dejan de funcionar al activar las listas de anuncios y privacidad.".to_owned(),
                url: Some(format!("{UASSETS_FILTERS}/unbreak.txt")),
                homepage: Some(UASSETS_HOME.to_owned()),
                group: "fixes".to_owned(),
                license: "GPL-3.0".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "ublock-annoyances".to_owned(),
                title: "uBlock filters — Molestias".to_owned(),
                description: "Reglas de uBlock Origin contra molestias web (avisos de cookies, suscripciones, ventanas emergentes y elementos que tapan el contenido). Desactivada por defecto; puede romper algunos sitios.".to_owned(),
                // `annoyances.txt` solo contiene `!#include annoyances-others.txt`; se
                // descarga directamente el archivo con las reglas.
                url: Some(format!("{UASSETS_FILTERS}/annoyances-others.txt")),
                homepage: Some(UASSETS_HOME.to_owned()),
                group: "annoyances".to_owned(),
                license: "GPL-3.0".to_owned(),
                default_enabled: false,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "easylist".to_owned(),
                title: "EasyList".to_owned(),
                description: "Lista principal de EasyList para bloquear anuncios; es la referencia mundial y el complemento habitual de uBlock filters.".to_owned(),
                url: Some("https://easylist.to/easylist/easylist.txt".to_owned()),
                homepage: Some("https://easylist.to/".to_owned()),
                group: "ads".to_owned(),
                license: "GPL-3.0 / CC-BY-SA-3.0".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "easyprivacy".to_owned(),
                title: "EasyPrivacy".to_owned(),
                description: "Lista de EasyList que bloquea rastreadores, píxeles de seguimiento y scripts de analítica invasivos.".to_owned(),
                url: Some("https://easylist.to/easylist/easyprivacy.txt".to_owned()),
                homepage: Some("https://easylist.to/".to_owned()),
                group: "privacy".to_owned(),
                license: "GPL-3.0 / CC-BY-SA-3.0".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "pgl".to_owned(),
                title: "Peter Lowe's Ad and tracking server list".to_owned(),
                description: "Lista de servidores de anuncios y rastreo de Peter Lowe en formato Adblock Plus; miles de dominios actualizados a diario.".to_owned(),
                url: Some("https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext".to_owned()),
                homepage: Some("https://pgl.yoyo.org/adservers/".to_owned()),
                group: "ads".to_owned(),
                license: "Free to use (pgl.yoyo.org)".to_owned(),
                default_enabled: true,
                internal: false,
                min_fetch_bytes: None,
            },
            ListEntry {
                id: "urlhaus".to_owned(),
                title: "URLhaus — Online Malicious URL Blocklist".to_owned(),
                description: "Bloquea URL maliciosas activas distribuidas por malware (datos de URLhaus de abuse.ch, filtro de malware-filter en formato Adblock/uBO). Es una lista grande (~40 MB): la descarga tarda y el análisis inicial puede notarse.".to_owned(),
                url: Some("https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-online.txt".to_owned()),
                homepage: Some("https://gitlab.com/malware-filter/urlhaus-filter".to_owned()),
                group: "security".to_owned(),
                license: "MIT".to_owned(),
                // ~40 MB y ~300k reglas: demasiado pesada para activarla por defecto
                // en un navegador que quiere ser ligero. El usuario puede activarla
                // con `kuruf lists enable urlhaus`.
                default_enabled: false,
                internal: false,
                // El archivo ronda los 39 MB (oct-dic 2026) y supera el límite por
                // defecto de 16 MiB del Fetcher; se deja margen para su crecimiento.
                min_fetch_bytes: Some(64 * 1024 * 1024),
            },
        ];
        Catalog { entries }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_has_eleven_unique_entries() {
        let cat = Catalog::builtin();
        assert_eq!(cat.entries().len(), 11);
        let mut ids: Vec<&str> = cat.entries().iter().map(|e| e.id.as_str()).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), total, "ids duplicados en el catálogo");
        assert_eq!(cat.entries()[0].id, INTERNAL_ID);
    }

    #[test]
    fn builtin_is_initialized_once() {
        let a = Catalog::builtin();
        let b = Catalog::builtin();
        assert!(std::ptr::eq(a, b));
    }

    #[test]
    fn internal_entry_is_well_formed() {
        let cat = Catalog::builtin();
        let internal = cat.entry(INTERNAL_ID).expect("entrada interna");
        assert!(internal.internal);
        assert!(internal.url.is_none());
        assert!(internal.default_enabled);
        assert_eq!(internal.license, "GPL-3.0-or-later");
        assert_eq!(internal.group, "kuruf");
        let text = internal_list_text();
        assert!(text.starts_with("[Adblock Plus 2.0]"));
        let _ = internal;
    }

    #[test]
    fn every_public_entry_has_https_url_and_metadata() {
        let cat = Catalog::builtin();
        for e in cat.entries() {
            assert!(!e.id.is_empty());
            assert!(!e.title.trim().is_empty(), "título vacío en {}", e.id);
            assert!(
                !e.description.trim().is_empty(),
                "descripción vacía en {}",
                e.id
            );
            assert!(!e.group.trim().is_empty(), "grupo vacío en {}", e.id);
            assert!(!e.license.trim().is_empty(), "licencia vacía en {}", e.id);
            assert!(
                e.homepage
                    .as_deref()
                    .is_some_and(|h| h.starts_with("https://")),
                "homepage no https en {}",
                e.id
            );
            assert!(is_valid_list_id(&e.id), "id no válido: {}", e.id);
            if e.id == INTERNAL_ID {
                assert!(e.internal);
                assert!(e.url.is_none());
            } else {
                assert!(!e.internal, "{} no debería ser interna", e.id);
                let url = e.url.as_deref().expect("url de lista pública");
                assert!(
                    url.starts_with("https://"),
                    "url no https en {}: {url}",
                    e.id
                );
                assert!(!url.contains(' '), "url con espacios en {}", e.id);
                assert!(e.min_fetch_bytes.is_none() || e.id == "urlhaus");
            }
        }
    }

    #[test]
    fn default_enabled_matches_config_contract() {
        let cat = Catalog::builtin();
        assert_eq!(
            cat.default_enabled_ids(),
            vec![
                "kuruf-internal",
                "ublock-filters",
                "ublock-privacy",
                "ublock-badware",
                "ublock-quick-fixes",
                "ublock-unbreak",
                "easylist",
                "easyprivacy",
                "pgl",
            ]
        );
        let annoyances = cat.entry("ublock-annoyances").expect("annoyances");
        assert!(!annoyances.default_enabled);
        assert!(annoyances.url.is_some());
        // URLhaus (~40 MB) está disponible pero no activa por defecto (ligereza).
        let urlhaus = cat.entry("urlhaus").expect("urlhaus");
        assert!(!urlhaus.default_enabled);
    }

    #[test]
    fn verified_urls_are_the_expected_ones() {
        let cat = Catalog::builtin();
        let url = |id: &str| {
            cat.entry(id)
                .and_then(|e| e.url.clone())
                .unwrap_or_default()
        };
        assert_eq!(
            url("ublock-filters"),
            "https://ublockorigin.github.io/uAssets/filters/filters.txt"
        );
        assert_eq!(
            url("ublock-privacy"),
            "https://ublockorigin.github.io/uAssets/filters/privacy.txt"
        );
        assert_eq!(
            url("ublock-badware"),
            "https://ublockorigin.github.io/uAssets/filters/badware.txt"
        );
        assert_eq!(
            url("ublock-quick-fixes"),
            "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt"
        );
        assert_eq!(
            url("ublock-unbreak"),
            "https://ublockorigin.github.io/uAssets/filters/unbreak.txt"
        );
        assert_eq!(
            url("ublock-annoyances"),
            "https://ublockorigin.github.io/uAssets/filters/annoyances-others.txt"
        );
        assert_eq!(url("easylist"), "https://easylist.to/easylist/easylist.txt");
        assert_eq!(
            url("easyprivacy"),
            "https://easylist.to/easylist/easyprivacy.txt"
        );
        assert_eq!(
            url("pgl"),
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext"
        );
        assert_eq!(
            url("urlhaus"),
            "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-online.txt"
        );
        let urlhaus = cat.entry("urlhaus").expect("urlhaus");
        assert!(urlhaus
            .min_fetch_bytes
            .is_some_and(|n| n as u64 > 39_222_675));
    }

    #[test]
    fn entry_lookup() {
        let cat = Catalog::builtin();
        assert!(cat.entry("no-existe").is_none());
        assert_eq!(
            cat.entry("easylist").map(|e| e.title.as_str()),
            Some("EasyList")
        );
        assert!(cat.entry(INTERNAL_ID).is_some());
    }

    #[test]
    fn with_extra_adds_valid_subscriptions_and_ignores_duplicates() {
        let cat = Catalog::builtin();
        let extra = vec![
            (
                "mia-list-1".to_owned(),
                "  Mi lista  ".to_owned(),
                " https://example.org/list.txt ".to_owned(),
            ),
            // duplicado del catálogo base -> se ignora
            (
                "easylist".to_owned(),
                "Otro título".to_owned(),
                "https://evil.example/x.txt".to_owned(),
            ),
            // duplicado de la suscripción anterior -> gana la primera
            (
                "mia-list-1".to_owned(),
                "Otro título".to_owned(),
                "https://example.org/otra.txt".to_owned(),
            ),
            // interno reservado
            (
                "kuruf-internal".to_owned(),
                "X".to_owned(),
                "https://example.org/x.txt".to_owned(),
            ),
            // ids inválidos
            (
                "../escape".to_owned(),
                "Mal".to_owned(),
                "https://example.org/x.txt".to_owned(),
            ),
            (
                "".to_owned(),
                "Vacío".to_owned(),
                "https://example.org/x.txt".to_owned(),
            ),
            (
                "con espacio".to_owned(),
                "Mal".to_owned(),
                "https://example.org/x.txt".to_owned(),
            ),
            // URL vacía
            ("sin-url".to_owned(), "Sin URL".to_owned(), "   ".to_owned()),
            // título vacío -> se usa el id; sin espacios en el id
            (
                "  mia-list-2 ".to_owned(),
                "   ".to_owned(),
                "https://example.net/filters.txt".to_owned(),
            ),
        ];
        let ext = cat.with_extra(&extra);
        assert_eq!(
            cat.entries().len(),
            11,
            "el catálogo original no debe cambiar"
        );
        assert_eq!(ext.entries().len(), 13);

        let e1 = ext.entry("mia-list-1").expect("mia-list-1");
        assert_eq!(e1.title, "Mi lista");
        assert_eq!(e1.url.as_deref(), Some("https://example.org/list.txt"));
        assert_eq!(e1.homepage, None);
        assert_eq!(e1.group, "custom");
        assert!(e1.default_enabled);
        assert!(!e1.internal);
        assert!(!e1.description.is_empty());
        assert!(!e1.license.is_empty());

        let e2 = ext.entry("mia-list-2").expect("mia-list-2");
        assert_eq!(e2.title, "mia-list-2");
        assert_eq!(e2.url.as_deref(), Some("https://example.net/filters.txt"));

        // La entrada base no fue reemplazada.
        assert_eq!(
            ext.entry("easylist").map(|e| e.title.as_str()),
            Some("EasyList")
        );
        assert!(ext.entry("sin-url").is_none());
        assert!(ext.entry("../escape").is_none());
        assert_eq!(
            ext.entries()
                .iter()
                .filter(|e| e.id == "mia-list-1")
                .count(),
            1
        );

        // Las adicionales quedan activadas por defecto, al final y en orden.
        let defaults = ext.default_enabled_ids();
        assert_eq!(
            &defaults[defaults.len() - 2..],
            &["mia-list-1", "mia-list-2"]
        );
        assert!(!defaults.iter().any(|id| id == "ublock-annoyances"));
    }

    #[test]
    fn with_extra_with_no_extras_is_identity() {
        let cat = Catalog::builtin();
        assert_eq!(cat.with_extra(&[]), cat.clone());
    }

    #[test]
    fn list_entry_serde_roundtrip_and_forward_compat() {
        let cat = Catalog::builtin();
        for e in cat.entries() {
            let json = serde_json::to_string(e).expect("serializar");
            let back: ListEntry = serde_json::from_str(&json).expect("deserializar");
            assert_eq!(&back, e);
        }
        // JSON sin el campo añadido `min_fetch_bytes` debe seguir deserializando.
        let legacy = r#"{
            "id":"x","title":"X","description":"d","url":"https://example.org/x.txt",
            "homepage":null,"group":"custom","license":"MIT",
            "default_enabled":true,"internal":false
        }"#;
        let e: ListEntry = serde_json::from_str(legacy).expect("compatibilidad hacia atrás");
        assert_eq!(e.id, "x");
        assert_eq!(e.min_fetch_bytes, None);
    }
}
