// SPDX-License-Identifier: GPL-3.0-or-later
//! Estado y lógica pura de la ventana de ajustes.
//!
//! Los ajustes editan un **borrador** de [`Config`] que solo se guarda en disco y se
//! aplica al pulsar «Guardar cambios». «Descartar» cierra la ventana sin tocar la
//! configuración activa.

use std::collections::BTreeMap;
use std::path::Path;

use kuruf_config::{Config, Subscription};
use kuruf_lists::{is_valid_list_id, Catalog, ListStore};
use url::Url;

/// Secciones de la ventana de ajustes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    /// Privacidad (parámetros, cabeceras, referer, GPC/DNT, HTTPS, hardening).
    Privacidad,
    /// Filtros (interruptor general, sitios de confianza, reglas dinámicas).
    Filtros,
    /// Listas de filtros, suscripciones y actualización.
    Listas,
    /// Proxy local y CA.
    Proxy,
    /// Tema e idioma.
    General,
    /// Marca, versión, licencia y créditos (dentro de Ajustes).
    AcercaDe,
}

impl SettingsSection {
    /// Todas las secciones, en el orden del panel lateral.
    pub const ALL: [SettingsSection; 6] = [
        SettingsSection::Privacidad,
        SettingsSection::Filtros,
        SettingsSection::Listas,
        SettingsSection::Proxy,
        SettingsSection::General,
        SettingsSection::AcercaDe,
    ];

    /// Nombre visible de la sección.
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Privacidad => "Privacidad",
            SettingsSection::Filtros => "Filtros",
            SettingsSection::Listas => "Listas",
            SettingsSection::Proxy => "Proxy",
            SettingsSection::General => "General",
            SettingsSection::AcercaDe => "Acerca de",
        }
    }
}

/// Metadatos de caché de una lista (tamaño y fecha de descarga).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CachedListInfo {
    /// Tamaño en bytes del texto cacheado.
    pub bytes: usize,
    /// Marca UNIX (segundos) de la última descarga.
    pub fetched_at_unix: u64,
}

/// Lee los metadatos de la caché de listas de `lists_dir`.
pub fn read_cache(lists_dir: &Path) -> BTreeMap<String, CachedListInfo> {
    ListStore::new(lists_dir)
        .metas()
        .into_iter()
        .map(|meta| {
            (
                meta.id,
                CachedListInfo {
                    bytes: meta.bytes,
                    fetched_at_unix: meta.fetched_at_unix,
                },
            )
        })
        .collect()
}

/// Mensaje breve de resultado de una operación dentro de Ajustes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feedback {
    /// Texto del mensaje.
    pub text: String,
    /// `true` si es un error (se muestra en rojo).
    pub error: bool,
}

impl Feedback {
    /// Mensaje de éxito.
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            error: false,
        }
    }

    /// Mensaje de error.
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            error: true,
        }
    }
}

/// Borrador y estado efímero de la ventana de ajustes.
#[derive(Clone, Debug)]
pub struct SettingsState {
    /// Copia editable de la configuración.
    pub draft: Config,
    /// Sección visible.
    pub section: SettingsSection,
    /// Texto editable de `privacy.extra_params` (separado por comas o líneas).
    pub extra_params_text: String,
    /// Texto editable de `privacy.allow_params`.
    pub allow_params_text: String,
    /// Texto editable de `proxy.ca_dir` (vacío = `None`).
    pub ca_dir_text: String,
    /// Entrada para añadir un sitio de confianza.
    pub new_trusted: String,
    /// Mensaje de la última operación con sitios de confianza.
    pub trusted_message: Option<Feedback>,
    /// Campos del formulario de nueva suscripción.
    pub new_sub_id: String,
    /// Título de la nueva suscripción.
    pub new_sub_title: String,
    /// URL de la nueva suscripción.
    pub new_sub_url: String,
    /// Mensaje de la última operación con suscripciones.
    pub sub_message: Option<Feedback>,
    /// Caché de listas conocida (se refresca al abrir y tras actualizar).
    pub cache: BTreeMap<String, CachedListInfo>,
    /// Error de la última tentativa de guardado.
    pub save_error: Option<String>,
}

impl SettingsState {
    /// Crea el borrador a partir de la configuración activa.
    pub fn new(config: &Config, section: SettingsSection) -> Self {
        let cache = read_cache(&config.lists_dir());
        Self {
            draft: config.clone(),
            section,
            extra_params_text: config.privacy.extra_params.join(", "),
            allow_params_text: config.privacy.allow_params.join(", "),
            ca_dir_text: config.proxy.ca_dir.clone().unwrap_or_default(),
            new_trusted: String::new(),
            trusted_message: None,
            new_sub_id: String::new(),
            new_sub_title: String::new(),
            new_sub_url: String::new(),
            sub_message: None,
            cache,
            save_error: None,
        }
    }

    /// Relee los metadatos de la caché de listas.
    pub fn refresh_cache(&mut self, lists_dir: &Path) {
        self.cache = read_cache(lists_dir);
    }
}

/// Convierte un texto con nombres separados por comas, punto y coma, espacios o
/// saltos de línea en una lista limpia (sin vacíos ni duplicados sin distinguir
/// mayúsculas).
pub fn parse_name_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for token in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        if !out
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(token))
        {
            out.push(token.to_string());
        }
    }
    out
}

/// Añade un sitio de confianza a `list` tras normalizarlo. Devuelve el host añadido
/// o un mensaje de error legible.
pub fn add_trusted_site(list: &mut Vec<String>, raw: &str) -> Result<String, String> {
    let Some(site) = crate::omnibox::normalize_site_entry(raw) else {
        return Err("Sitio no válido. Escribe un dominio como ejemplo.com.".to_string());
    };
    if crate::omnibox::host_in_sites(&site, list) {
        return Err(format!(
            "«{site}» ya está en la lista de sitios de confianza."
        ));
    }
    list.push(site.clone());
    Ok(site)
}

/// Añade una suscripción adicional al borrador, validando id y URL.
pub fn add_extra_subscription(
    draft: &mut Config,
    raw_id: &str,
    raw_title: &str,
    raw_url: &str,
) -> Result<String, String> {
    let id = raw_id.trim();
    let url_text = raw_url.trim();
    let title = raw_title.trim();

    if id.is_empty() {
        return Err("El identificador no puede estar vacío.".to_string());
    }
    if id == kuruf_lists::INTERNAL_ID {
        return Err("«kuruf-internal» está reservado para la lista interna.".to_string());
    }
    if !is_valid_list_id(id) {
        return Err(
            "Identificador no válido: usa minúsculas, números, guiones o guiones bajos (sin espacios ni rutas)."
                .to_string(),
        );
    }
    if Catalog::builtin().entry(id).is_some() {
        return Err(format!("«{id}» ya existe en el catálogo base."));
    }
    if draft.lists.extra_subscriptions.iter().any(|s| s.id == id) {
        return Err(format!(
            "Ya hay una suscripción con el identificador «{id}»."
        ));
    }
    match Url::parse(url_text) {
        Ok(parsed)
            if matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some() => {}
        _ => {
            return Err(
                "URL no válida: debe empezar por http:// o https:// y tener un host.".to_string(),
            )
        }
    }
    let title = if title.is_empty() { id } else { title };
    draft.lists.extra_subscriptions.push(Subscription {
        id: id.to_string(),
        title: title.to_string(),
        url: url_text.to_string(),
    });
    if !draft.lists.enabled.iter().any(|e| e.trim() == id) {
        draft.lists.enabled.push(id.to_string());
    }
    Ok(title.to_string())
}

/// Quita una suscripción adicional (y su id de la lista de activas).
pub fn remove_extra_subscription(draft: &mut Config, id: &str) {
    draft.lists.extra_subscriptions.retain(|s| s.id != id);
    draft.lists.enabled.retain(|e| e.trim() != id);
}

/// Limpia listas de texto del borrador antes de validar y guardar:
/// `trusted_sites`, `extra_subscriptions`, `extra_params` y `allow_params`.
pub fn clean_config_lists(config: &mut Config) {
    let mut seen: Vec<String> = Vec::new();
    config.filters.trusted_sites.retain_mut(|raw| {
        let Some(site) = crate::omnibox::normalize_site_entry(raw) else {
            return false;
        };
        if seen.contains(&site) {
            return false;
        }
        seen.push(site.clone());
        *raw = site;
        true
    });
    config.privacy.extra_params = parse_name_list(&config.privacy.extra_params.join(","));
    config.privacy.allow_params = parse_name_list(&config.privacy.allow_params.join(","));

    let mut seen_ids: Vec<String> = Vec::new();
    config.lists.extra_subscriptions.retain_mut(|sub| {
        sub.id = sub.id.trim().to_string();
        sub.url = sub.url.trim().to_string();
        sub.title = sub.title.trim().to_string();
        if sub.id.is_empty() || sub.url.is_empty() || seen_ids.contains(&sub.id) {
            return false;
        }
        if sub.title.is_empty() {
            sub.title = sub.id.clone();
        }
        seen_ids.push(sub.id.clone());
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_name_list_splits_and_dedupes() {
        assert_eq!(
            parse_name_list(" utm_a, utm_b\nUTM_A; gclid ,, "),
            vec![
                "utm_a".to_string(),
                "utm_b".to_string(),
                "gclid".to_string()
            ]
        );
        assert!(parse_name_list("  ,, ").is_empty());
    }

    #[test]
    fn add_trusted_site_normalizes_and_rejects_duplicates() {
        let mut list = Vec::new();
        assert_eq!(
            add_trusted_site(&mut list, "https://Ejemplo.com/x").unwrap(),
            "ejemplo.com"
        );
        // Los subdominios ya quedan cubiertos por la entrada padre.
        assert!(add_trusted_site(&mut list, "sub.ejemplo.com").is_err());
        assert!(add_trusted_site(&mut list, "otro.ejemplo.com").is_err());
        assert_eq!(
            add_trusted_site(&mut list, "otro.test").unwrap(),
            "otro.test"
        );
        assert!(add_trusted_site(&mut list, "   ").is_err());
        assert!(add_trusted_site(&mut list, "mal sitio").is_err());
        assert_eq!(
            list,
            vec!["ejemplo.com".to_string(), "otro.test".to_string()]
        );
    }

    #[test]
    fn extra_subscription_validation_and_removal() {
        let mut draft = Config::default();
        assert!(add_extra_subscription(&mut draft, "", "T", "https://x.test/l.txt").is_err());
        assert!(
            add_extra_subscription(&mut draft, "kuruf-internal", "T", "https://x.test/l.txt")
                .is_err()
        );
        assert!(
            add_extra_subscription(&mut draft, "easylist", "T", "https://x.test/l.txt").is_err()
        );
        assert!(
            add_extra_subscription(&mut draft, "con espacio", "T", "https://x.test/l.txt").is_err()
        );
        assert!(add_extra_subscription(&mut draft, "mi-lista", "T", "ftp://x.test/l.txt").is_err());
        assert!(add_extra_subscription(&mut draft, "mi-lista", "T", "no-es-url").is_err());

        let title = add_extra_subscription(
            &mut draft,
            "mi-lista",
            "  Mi lista ",
            " https://x.test/l.txt ",
        )
        .unwrap();
        assert_eq!(title, "Mi lista");
        assert_eq!(draft.lists.extra_subscriptions.len(), 1);
        assert!(draft.lists.enabled.contains(&"mi-lista".to_string()));
        // Duplicado.
        assert!(
            add_extra_subscription(&mut draft, "mi-lista", "Otra", "https://y.test/l.txt").is_err()
        );
        // Título vacío → id.
        add_extra_subscription(&mut draft, "otra-lista", "", "https://y.test/l.txt").unwrap();
        assert_eq!(draft.lists.extra_subscriptions[1].title, "otra-lista");

        remove_extra_subscription(&mut draft, "mi-lista");
        assert_eq!(draft.lists.extra_subscriptions.len(), 1);
        assert!(!draft.lists.enabled.contains(&"mi-lista".to_string()));
    }

    #[test]
    fn clean_config_lists_trims_and_dedupes() {
        let mut cfg = Config::default();
        cfg.filters.trusted_sites = vec![
            " https://Ejemplo.com/x ".into(),
            "ejemplo.com".into(),
            "".into(),
            "otro.test".into(),
        ];
        cfg.privacy.extra_params = vec![" utm_x ".into(), "".into(), "UTM_X".into(), "foo".into()];
        cfg.lists.extra_subscriptions = vec![
            Subscription {
                id: " a ".into(),
                title: " ".into(),
                url: " https://a.test/l ".into(),
            },
            Subscription {
                id: "a".into(),
                title: "Dup".into(),
                url: "https://b.test/l".into(),
            },
            Subscription {
                id: "sin-url".into(),
                title: "X".into(),
                url: "  ".into(),
            },
        ];
        clean_config_lists(&mut cfg);
        assert_eq!(
            cfg.filters.trusted_sites,
            vec!["ejemplo.com".to_string(), "otro.test".to_string()]
        );
        assert_eq!(
            cfg.privacy.extra_params,
            vec!["utm_x".to_string(), "foo".to_string()]
        );
        assert_eq!(cfg.lists.extra_subscriptions.len(), 1);
        assert_eq!(cfg.lists.extra_subscriptions[0].id, "a");
        assert_eq!(cfg.lists.extra_subscriptions[0].title, "a");
        assert_eq!(cfg.lists.extra_subscriptions[0].url, "https://a.test/l");
    }
}
