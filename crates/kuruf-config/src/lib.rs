// SPDX-License-Identifier: GPL-3.0-or-later
//! Configuración de Kürüf: carga/guardado TOML, valores por defecto privados y rutas
//! de datos.
//!
//! El archivo de configuración tiene las secciones `[general]`, `[privacy]`,
//! `[filters]`, `[lists]`, `[proxy]` y `[storage]`. Todas las secciones y campos son
//! opcionales: los campos ausentes toman el valor de [`Default`] y los campos
//! desconocidos se ignoran.
//!
//! # Decisiones de semántica
//!
//! - [`Config::load`] **no** llama a [`Config::validate`]: un archivo con valores fuera
//!   de rango se carga tal cual y el llamante decide cuándo validar (y recibe los avisos).
//! - [`Config::validate`] corrige: `general.locale` vacío → `"es"`; `general.theme`
//!   fuera de `kuruf-dark` / `kuruf-light` / `system` → `"kuruf-dark"`;
//!   `proxy.listen` que no parsea como [`std::net::SocketAddr`] → `"127.0.0.1:8787"`;
//!   `lists.update_interval_hours` fuera de `1..=720` → *clamp* al límite más cercano;
//!   `lists.enabled` → recorta espacios, elimina ids vacíos y duplicados (conservando el
//!   primer orden de aparición). Devuelve `Err(avisos)` solo si hubo alguna corrección.
//! - [`Config::save`] escribe primero en un archivo temporal hermano y luego renombra.
//!   En Windows `std::fs::rename` falla si el destino existe, así que en ese caso se
//!   borra el destino y se reintenta (pequeña ventana no atómica, ver rustdoc de `save`).
//! - `storage.data_dir` y `proxy.ca_dir` vacíos o con solo espacios se tratan como
//!   `None` (se usa la carpeta por defecto).

use std::fmt;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use kuruf_privacy::PrivacyConfig;
use serde::{Deserialize, Serialize};

/// Locale por defecto.
pub const DEFAULT_LOCALE: &str = "es";
/// Tema por defecto.
pub const DEFAULT_THEME: &str = "kuruf-dark";
/// Temas admitidos.
pub const VALID_THEMES: &[&str] = &["kuruf-dark", "kuruf-light", "system"];
/// Dirección de escucha por defecto del proxy local.
pub const DEFAULT_LISTEN: &str = "127.0.0.1:8787";
/// Intervalo de actualización por defecto (horas).
pub const DEFAULT_UPDATE_INTERVAL_HOURS: u32 = 24;
/// Intervalo mínimo de actualización (horas).
pub const MIN_UPDATE_INTERVAL_HOURS: u32 = 1;
/// Intervalo máximo de actualización (horas).
pub const MAX_UPDATE_INTERVAL_HOURS: u32 = 720;
/// Listas activas por defecto.
pub const DEFAULT_ENABLED_LISTS: &[&str] = &[
    "kuruf-internal",
    "ublock-filters",
    "ublock-privacy",
    "ublock-badware",
    "ublock-quick-fixes",
    "ublock-unbreak",
    "easylist",
    "easyprivacy",
    "pgl",
];

/// Configuración completa de Kürüf (raíz del archivo `config.toml`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Opciones generales (idioma y tema).
    pub general: GeneralConfig,
    /// Capa de privacidad (ver `kuruf_privacy::PrivacyConfig`).
    pub privacy: PrivacyConfig,
    /// Filtrado de red/cosmética.
    pub filters: FiltersConfig,
    /// Listas de filtros y suscripciones.
    pub lists: ListsConfig,
    /// Proxy local.
    pub proxy: ProxyConfig,
    /// Almacenamiento de datos.
    pub storage: StorageConfig,
}

/// Sección `[general]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// Código de idioma (por defecto `"es"`).
    pub locale: String,
    /// Tema de la interfaz: `"kuruf-dark"`, `"kuruf-light"` o `"system"`.
    pub theme: String,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            locale: DEFAULT_LOCALE.to_string(),
            theme: DEFAULT_THEME.to_string(),
        }
    }
}

/// Sección `[filters]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FiltersConfig {
    /// Interruptor general del filtrado (si es `false` no se bloquea nada; la
    /// privacidad sigue aplicándose).
    pub enabled: bool,
    /// Líneas en formato «My rules» de la matriz dinámica.
    pub dynamic_rules: Vec<String>,
    /// Hosts donde todo el filtrado se desactiva.
    pub trusted_sites: Vec<String>,
}

impl Default for FiltersConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            dynamic_rules: Vec::new(),
            trusted_sites: Vec::new(),
        }
    }
}

/// Suscripción de lista adicional definida por el usuario.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Subscription {
    /// Identificador estable de la suscripción.
    pub id: String,
    /// Título visible.
    pub title: String,
    /// URL de descarga de la lista.
    pub url: String,
}

/// Sección `[lists]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListsConfig {
    /// Actualización automática de listas.
    pub auto_update: bool,
    /// Intervalo de actualización en horas (validado: `1..=720`).
    pub update_interval_hours: u32,
    /// Ids de listas activas.
    pub enabled: Vec<String>,
    /// Suscripciones adicionales del usuario.
    pub extra_subscriptions: Vec<Subscription>,
}

impl Default for ListsConfig {
    fn default() -> Self {
        Self {
            auto_update: true,
            update_interval_hours: DEFAULT_UPDATE_INTERVAL_HOURS,
            enabled: DEFAULT_ENABLED_LISTS
                .iter()
                .map(|id| (*id).to_string())
                .collect(),
            extra_subscriptions: Vec::new(),
        }
    }
}

/// Sección `[proxy]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxyConfig {
    /// Dirección de escucha del proxy local (debe parsear como `SocketAddr`).
    pub listen: String,
    /// Inyectar CSS/ocultación cosmética en las páginas.
    pub inject_cosmetics: bool,
    /// Inyectar scriptlets en las páginas.
    pub inject_scriptlets: bool,
    /// Directorio de la CA local; `None` implica `<data_dir>/ca`.
    pub ca_dir: Option<String>,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            listen: DEFAULT_LISTEN.to_string(),
            inject_cosmetics: true,
            inject_scriptlets: true,
            ca_dir: None,
        }
    }
}

/// Sección `[storage]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StorageConfig {
    /// Directorio de datos; `None` implica [`Config::default_data_dir`].
    pub data_dir: Option<String>,
}

/// Error de carga, guardado o serialización de la configuración.
#[derive(Debug)]
pub enum ConfigError {
    /// Error de entrada/salida.
    Io(std::io::Error),
    /// TOML sintáctica o semánticamente inválido (tipos incorrectos, etc.).
    Parse(toml::de::Error),
    /// No se pudo serializar la configuración a TOML.
    Serialize(toml::ser::Error),
    /// Configuración inválida detectada fuera de la deserialización.
    Invalid(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Io(err) => write!(f, "error de E/S al acceder a la configuración: {err}"),
            ConfigError::Parse(err) => write!(f, "TOML inválido: {err}"),
            ConfigError::Serialize(err) => {
                write!(f, "no se pudo serializar la configuración a TOML: {err}")
            }
            ConfigError::Invalid(msg) => write!(f, "configuración inválida: {msg}"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ConfigError::Io(err) => Some(err),
            ConfigError::Parse(err) => Some(err),
            ConfigError::Serialize(err) => Some(err),
            ConfigError::Invalid(_) => None,
        }
    }
}

impl From<std::io::Error> for ConfigError {
    fn from(err: std::io::Error) -> Self {
        ConfigError::Io(err)
    }
}

impl From<toml::de::Error> for ConfigError {
    fn from(err: toml::de::Error) -> Self {
        ConfigError::Parse(err)
    }
}

impl From<toml::ser::Error> for ConfigError {
    fn from(err: toml::ser::Error) -> Self {
        ConfigError::Serialize(err)
    }
}

impl Config {
    /// Carga la configuración de `path`.
    ///
    /// Si el archivo no existe devuelve `Ok(Config::default())` (sin error). Cualquier
    /// otro error de E/S o de TOML se propaga. No aplica [`Config::validate`].
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml_str(&text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(err) => Err(ConfigError::Io(err)),
        }
    }

    /// Parsea una configuración desde texto TOML.
    ///
    /// Los campos ausentes usan los valores por defecto y los desconocidos se ignoran.
    pub fn from_toml_str(s: &str) -> Result<Config, ConfigError> {
        toml::from_str::<Config>(s).map_err(ConfigError::Parse)
    }

    /// Serializa la configuración a TOML legible.
    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        toml::to_string_pretty(self).map_err(ConfigError::Serialize)
    }

    /// Guarda la configuración en `path` de forma robusta.
    ///
    /// Crea los directorios padre si no existen, escribe en un archivo temporal en el
    /// mismo directorio, hace `sync_all` y renombra sobre el destino. Si el destino ya
    /// existe y el renombrado falla (comportamiento de `std::fs::rename` en Windows), se
    /// borra el destino y se reintenta el renombrado. En ese caso concreto (solo
    /// Windows, sobrescribiendo) existe una ventana mínima sin archivo; el archivo
    /// temporal se elimina si algo falla.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let text = self.to_toml_string()?;

        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).map_err(ConfigError::Io)?;
            }
        }

        let tmp = temp_sibling(path);
        let write_result = (|| -> std::io::Result<()> {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = std::fs::remove_file(&tmp);
            return Err(ConfigError::Io(err));
        }

        if let Err(first) = std::fs::rename(&tmp, path) {
            // En Windows el renombrado sobre un archivo existente falla: se borra el
            // destino y se reintenta.
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(ConfigError::Io(first));
                }
            }
            if let Err(second) = std::fs::rename(&tmp, path) {
                let _ = std::fs::remove_file(&tmp);
                return Err(ConfigError::Io(second));
            }
        }
        Ok(())
    }

    /// Valida y corrige valores fuera de rango o inválidos.
    ///
    /// Correcciones aplicadas (cada una genera un aviso):
    ///
    /// - `general.locale` vacío o solo con espacios → `"es"`.
    /// - `general.theme` distinto de `"kuruf-dark"`, `"kuruf-light"` o `"system"` →
    ///   `"kuruf-dark"`.
    /// - `proxy.listen` que no parsea como [`std::net::SocketAddr`] → `"127.0.0.1:8787"`.
    /// - `lists.update_interval_hours` fuera de `1..=720` → se ajusta al límite más
    ///   cercano (`clamp`).
    /// - `lists.enabled`: se recortan espacios de cada id, se eliminan los ids vacíos y
    ///   los duplicados (conservando la primera aparición y el orden).
    ///
    /// Devuelve `Ok(())` si no hubo nada que corregir o `Err(avisos)` con un mensaje
    /// legible por corrección.
    pub fn validate(&mut self) -> Result<(), Vec<String>> {
        let mut warnings: Vec<String> = Vec::new();

        if self.general.locale.trim().is_empty() {
            warnings.push(format!(
                "general.locale vacío; se restablece a «{DEFAULT_LOCALE}»"
            ));
            self.general.locale = DEFAULT_LOCALE.to_string();
        }

        if !VALID_THEMES.contains(&self.general.theme.as_str()) {
            warnings.push(format!(
                "general.theme «{}» no válido; se restablece a «{DEFAULT_THEME}»",
                self.general.theme
            ));
            self.general.theme = DEFAULT_THEME.to_string();
        }

        if self.proxy.listen.parse::<SocketAddr>().is_err() {
            warnings.push(format!(
                "proxy.listen «{}» no es una dirección SocketAddr válida; se restablece a «{DEFAULT_LISTEN}»",
                self.proxy.listen
            ));
            self.proxy.listen = DEFAULT_LISTEN.to_string();
        }

        let hours = self.lists.update_interval_hours;
        if !(MIN_UPDATE_INTERVAL_HOURS..=MAX_UPDATE_INTERVAL_HOURS).contains(&hours) {
            let fixed = hours.clamp(MIN_UPDATE_INTERVAL_HOURS, MAX_UPDATE_INTERVAL_HOURS);
            warnings.push(format!(
                "lists.update_interval_hours={hours} fuera de rango ({MIN_UPDATE_INTERVAL_HOURS}..={MAX_UPDATE_INTERVAL_HOURS}); ajustado a {fixed}"
            ));
            self.lists.update_interval_hours = fixed;
        }

        let mut seen = std::collections::HashSet::new();
        let mut cleaned: Vec<String> = Vec::with_capacity(self.lists.enabled.len());
        let mut trimmed = 0usize;
        let mut empty = 0usize;
        let mut duplicates = 0usize;
        for raw in &self.lists.enabled {
            let id = raw.trim();
            if id.is_empty() {
                empty += 1;
                continue;
            }
            if id.len() != raw.len() {
                trimmed += 1;
            }
            if seen.insert(id.to_string()) {
                cleaned.push(id.to_string());
            } else {
                duplicates += 1;
            }
        }
        if trimmed > 0 {
            warnings.push(format!(
                "lists.enabled: {trimmed} id(s) tenían espacios y se recortaron"
            ));
        }
        if empty > 0 {
            warnings.push(format!(
                "lists.enabled: {empty} id(s) vacío(s) eliminado(s)"
            ));
        }
        if duplicates > 0 {
            warnings.push(format!(
                "lists.enabled: {duplicates} id(s) duplicado(s) eliminado(s)"
            ));
        }
        self.lists.enabled = cleaned;

        if warnings.is_empty() {
            Ok(())
        } else {
            Err(warnings)
        }
    }

    /// Directorio de datos por defecto del usuario.
    ///
    /// Prioridad: variable de entorno `KURUF_DATA_DIR` (si no está vacía) →
    /// `%APPDATA%\Kuruf` en Windows → `~/Library/Application Support/Kuruf` en macOS →
    /// `~/.local/share/kuruf` en el resto (Linux). Si no hay ninguna variable de entorno
    /// disponible, devuelve `.kuruf` en el directorio actual.
    pub fn default_data_dir() -> PathBuf {
        if let Some(dir) = env_non_empty("KURUF_DATA_DIR") {
            return PathBuf::from(dir);
        }
        if cfg!(target_os = "windows") {
            if let Some(appdata) = env_non_empty("APPDATA") {
                return PathBuf::from(appdata).join("Kuruf");
            }
            if let Some(profile) = env_non_empty("USERPROFILE") {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Roaming")
                    .join("Kuruf");
            }
        } else if cfg!(target_os = "macos") {
            if let Some(home) = home_dir() {
                return home
                    .join("Library")
                    .join("Application Support")
                    .join("Kuruf");
            }
        } else if let Some(home) = home_dir() {
            return home.join(".local").join("share").join("kuruf");
        }
        home_dir()
            .map(|home| home.join(".kuruf"))
            .unwrap_or_else(|| PathBuf::from(".kuruf"))
    }

    /// Directorio de datos efectivo: `storage.data_dir` si es no vacío; si no,
    /// [`Config::default_data_dir`].
    pub fn data_dir(&self) -> PathBuf {
        match &self.storage.data_dir {
            Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
            _ => Self::default_data_dir(),
        }
    }

    /// Directorio de listas: `<data_dir>/lists`.
    pub fn lists_dir(&self) -> PathBuf {
        self.data_dir().join("lists")
    }

    /// Directorio de perfiles: `<data_dir>/profile`.
    pub fn profile_dir(&self) -> PathBuf {
        self.data_dir().join("profile")
    }

    /// Directorio de la CA local: `proxy.ca_dir` si es no vacío; si no,
    /// `<data_dir>/ca`.
    pub fn ca_dir(&self) -> PathBuf {
        match &self.proxy.ca_dir {
            Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
            _ => self.data_dir().join("ca"),
        }
    }

    /// Ruta del archivo de configuración por defecto: `<default_data_dir>/config.toml`.
    pub fn default_config_path() -> PathBuf {
        Self::default_data_dir().join("config.toml")
    }
}

/// Devuelve el valor de una variable de entorno si existe y no está vacío.
fn env_non_empty(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

/// Directorio personal del usuario según variables de entorno (sin dependencias).
fn home_dir() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        if let Some(profile) = env_non_empty("USERPROFILE") {
            return Some(PathBuf::from(profile));
        }
        if let (Some(drive), Some(path)) = (env_non_empty("HOMEDRIVE"), env_non_empty("HOMEPATH")) {
            let mut joined = drive;
            joined.push(path);
            return Some(PathBuf::from(joined));
        }
    }
    env_non_empty("HOME").map(PathBuf::from)
}

/// Nombre de archivo temporal hermano al destino (mismo directorio para que el
/// renombrado sea atómico dentro del mismo volumen).
fn temp_sibling(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let base = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.toml");
    let name = format!(".{base}.tmp-{}-{nanos}-{seq}", std::process::id());
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(name),
        _ => PathBuf::from(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_sibling_is_in_same_directory_with_hidden_prefix() {
        let p = temp_sibling(Path::new("/tmp/x/config.toml"));
        assert_eq!(p.parent(), Some(Path::new("/tmp/x")));
        let name = p.file_name().and_then(|n| n.to_str()).expect("utf8");
        assert!(name.starts_with(".config.toml.tmp-"), "{name}");

        let p2 = temp_sibling(Path::new("config.toml"));
        assert_eq!(p2.parent(), Some(Path::new("")));
        let name2 = p2.file_name().and_then(|n| n.to_str()).expect("utf8");
        assert!(name2.starts_with(".config.toml.tmp-"), "{name2}");
    }

    #[test]
    fn temp_siblings_are_unique() {
        let a = temp_sibling(Path::new("config.toml"));
        let b = temp_sibling(Path::new("config.toml"));
        assert_ne!(a, b);
    }

    #[test]
    fn config_error_display_and_source() {
        let err = ConfigError::Invalid("motivo".to_string());
        assert!(err.to_string().contains("motivo"));
        assert!(std::error::Error::source(&err).is_none());

        let io = ConfigError::Io(std::io::Error::other("fallo"));
        assert!(io.to_string().contains("fallo"));
        assert!(std::error::Error::source(&io).is_some());
    }
}
