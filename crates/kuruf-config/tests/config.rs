// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de integración de `kuruf-config` (sin depender de variables de entorno
//! globales: los tests de `KURUF_DATA_DIR` viven en `env_data_dir.rs`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use kuruf_config::{
    Config, ConfigError, FiltersConfig, GeneralConfig, ListsConfig, ProxyConfig, StorageConfig,
    Subscription, DEFAULT_LISTEN, DEFAULT_THEME, DEFAULT_UPDATE_INTERVAL_HOURS, VALID_THEMES,
};
use kuruf_privacy::{ClientHintsMode, PrivacyConfig, ReferrerPolicy};

/// Directorio temporal único que se borra al salir del ámbito.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "kuruf-config-test-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("crear dir temporal");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn sample_custom_config(dir: &Path) -> Config {
    let mut cfg = Config::default();
    cfg.general.locale = "en".to_string();
    cfg.general.theme = "kuruf-light".to_string();

    cfg.privacy.enabled = false;
    cfg.privacy.strip_tracking_params = false;
    cfg.privacy.extra_params = vec!["ref_code".to_string(), "track_id".to_string()];
    cfg.privacy.allow_params = vec!["utm_source".to_string()];
    cfg.privacy.referrer_policy = ReferrerPolicy::StripAll;
    cfg.privacy.send_gpc = false;
    cfg.privacy.send_dnt = true;
    cfg.privacy.client_hints = ClientHintsMode::Disable;
    cfg.privacy.https_upgrade = true;
    cfg.privacy.strip_tracking_headers = false;
    cfg.privacy.hardening_js = false;
    cfg.privacy.disable_webrtc = true;

    cfg.filters.enabled = false;
    cfg.filters.dynamic_rules = vec![
        "example.com * script block".to_string(),
        "* ads.example.net image allow".to_string(),
    ];
    cfg.filters.trusted_sites = vec!["bank.example".to_string()];

    cfg.lists.auto_update = false;
    cfg.lists.update_interval_hours = 48;
    cfg.lists.enabled = vec!["kuruf-internal".to_string(), "easylist".to_string()];
    cfg.lists.extra_subscriptions = vec![Subscription {
        id: "mi-lista".to_string(),
        title: "Mi lista".to_string(),
        url: "https://example.org/lista.txt".to_string(),
    }];

    cfg.proxy.listen = "127.0.0.1:9999".to_string();
    cfg.proxy.inject_cosmetics = false;
    cfg.proxy.inject_scriptlets = false;
    cfg.proxy.ca_dir = Some(dir.join("mi-ca").to_string_lossy().into_owned());

    cfg.storage.data_dir = Some(dir.join("datos").to_string_lossy().into_owned());
    cfg
}

// ---------------------------------------------------------------------------
// Defaults
// ---------------------------------------------------------------------------

#[test]
fn defaults_complete() {
    let cfg = Config::default();

    assert_eq!(cfg.general.locale, "es");
    assert_eq!(cfg.general.theme, "kuruf-dark");

    assert_eq!(cfg.privacy, PrivacyConfig::default());
    assert!(cfg.privacy.enabled);
    assert!(cfg.privacy.strip_tracking_params);
    assert!(cfg.privacy.extra_params.is_empty());
    assert!(cfg.privacy.allow_params.is_empty());
    assert_eq!(
        cfg.privacy.referrer_policy,
        ReferrerPolicy::CrossOriginStrict
    );
    assert!(cfg.privacy.send_gpc);
    assert!(!cfg.privacy.send_dnt);
    assert_eq!(cfg.privacy.client_hints, ClientHintsMode::Minimize);
    assert!(!cfg.privacy.https_upgrade);
    assert!(cfg.privacy.strip_tracking_headers);
    assert!(cfg.privacy.hardening_js);
    assert!(!cfg.privacy.disable_webrtc);

    assert!(cfg.filters.enabled);
    assert!(cfg.filters.dynamic_rules.is_empty());
    assert!(cfg.filters.trusted_sites.is_empty());

    assert!(cfg.lists.auto_update);
    assert_eq!(cfg.lists.update_interval_hours, 24);
    assert_eq!(
        cfg.lists.enabled,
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
    assert!(cfg.lists.extra_subscriptions.is_empty());

    assert_eq!(cfg.proxy.listen, "127.0.0.1:8787");
    assert!(cfg.proxy.inject_cosmetics);
    assert!(cfg.proxy.inject_scriptlets);
    assert_eq!(cfg.proxy.ca_dir, None);

    assert_eq!(cfg.storage.data_dir, None);

    // Constantes y Default de cada sección coinciden con Config::default().
    assert_eq!(cfg.general, GeneralConfig::default());
    assert_eq!(cfg.filters, FiltersConfig::default());
    assert_eq!(cfg.lists, ListsConfig::default());
    assert_eq!(cfg.proxy, ProxyConfig::default());
    assert_eq!(cfg.storage, StorageConfig::default());
    assert_eq!(DEFAULT_LISTEN, "127.0.0.1:8787");
    assert_eq!(DEFAULT_THEME, "kuruf-dark");
    assert_eq!(DEFAULT_UPDATE_INTERVAL_HOURS, 24);
    assert_eq!(VALID_THEMES, &["kuruf-dark", "kuruf-light", "system"]);
}

// ---------------------------------------------------------------------------
// TOML: ida y vuelta, parciales, desconocidos, errores
// ---------------------------------------------------------------------------

#[test]
fn roundtrip_full_custom_config() {
    let tmp = TempDir::new("roundtrip");
    let cfg = sample_custom_config(tmp.path());

    let text = cfg.to_toml_string().expect("serializar");
    for section in [
        "[general]",
        "[privacy]",
        "[filters]",
        "[lists]",
        "[proxy]",
        "[storage]",
        "[[lists.extra_subscriptions]]",
    ] {
        assert!(text.contains(section), "falta {section} en:\n{text}");
    }
    // Enums de privacidad en kebab-case.
    assert!(text.contains("referrer_policy = \"strip-all\""), "{text}");
    assert!(text.contains("client_hints = \"disable\""), "{text}");

    let back = Config::from_toml_str(&text).expect("parsear");
    assert_eq!(back, cfg);
}

#[test]
fn roundtrip_default_config() {
    let cfg = Config::default();
    let text = cfg.to_toml_string().expect("serializar");
    let back = Config::from_toml_str(&text).expect("parsear");
    assert_eq!(back, cfg);
}

#[test]
fn empty_toml_yields_defaults() {
    assert_eq!(Config::from_toml_str("").expect("vacío"), Config::default());
    assert_eq!(
        Config::from_toml_str("   \n# solo comentarios\n\t\n").expect("comentarios"),
        Config::default()
    );
}

#[test]
fn partial_toml_fills_missing_with_defaults() {
    let text = r#"
[general]
theme = "system"

[privacy]
send_gpc = false
send_dnt = true
referrer_policy = "same-origin"
client_hints = "allow"

[lists]
update_interval_hours = 48
enabled = ["kuruf-internal"]

[storage]
data_dir = "D:/kuruf-data"
"#;
    let cfg = Config::from_toml_str(text).expect("parcial");
    let defaults = Config::default();

    assert_eq!(cfg.general.theme, "system");
    assert_eq!(cfg.general.locale, defaults.general.locale);

    assert!(!cfg.privacy.send_gpc);
    assert!(cfg.privacy.send_dnt);
    assert_eq!(cfg.privacy.referrer_policy, ReferrerPolicy::SameOrigin);
    assert_eq!(cfg.privacy.client_hints, ClientHintsMode::Allow);
    // Resto de privacidad por defecto.
    assert!(cfg.privacy.enabled);
    assert!(cfg.privacy.strip_tracking_params);
    assert!(cfg.privacy.hardening_js);

    assert_eq!(cfg.lists.update_interval_hours, 48);
    assert_eq!(cfg.lists.enabled, vec!["kuruf-internal"]);
    assert!(cfg.lists.auto_update);
    assert!(cfg.lists.extra_subscriptions.is_empty());

    assert_eq!(cfg.storage.data_dir.as_deref(), Some("D:/kuruf-data"));

    assert_eq!(cfg.filters, defaults.filters);
    assert_eq!(cfg.proxy, defaults.proxy);
}

#[test]
fn unknown_fields_are_ignored() {
    let text = r#"
[general]
locale = "fr"
campo_desconocido = 123

[privacy]
send_gpc = false
futuro = "x"

[filters]
enabled = true
otra_cosa = [1, 2, 3]

[lists]
desconocido = true

[[lists.extra_subscriptions]]
id = "extra"
url = "https://example.org/extra.txt"
nota = "sin título"

[proxy]
listen = "127.0.0.1:8788"

[storage]
data_dir = "C:/tmp/kuruf"

[seccion_que_no_existe]
a = 1
b = "dos"
"#;
    let cfg = Config::from_toml_str(text).expect("desconocidos ignorados");
    assert_eq!(cfg.general.locale, "fr");
    assert!(!cfg.privacy.send_gpc);
    assert_eq!(cfg.proxy.listen, "127.0.0.1:8788");
    assert_eq!(cfg.storage.data_dir.as_deref(), Some("C:/tmp/kuruf"));
    assert_eq!(cfg.lists.extra_subscriptions.len(), 1);
    let sub = &cfg.lists.extra_subscriptions[0];
    assert_eq!(sub.id, "extra");
    assert_eq!(sub.url, "https://example.org/extra.txt");
    // Campos ausentes del struct Subscription usan su Default.
    assert_eq!(sub.title, "");
}

#[test]
fn invalid_toml_syntax_is_parse_error() {
    for bad in [
        "esto no es toml === ",
        "[general\ntheme = \"x\"",
        "[privacy]\nsend_gpc = false\nsend_gpc = true\n",
        "[lists]\nupdate_interval_hours = ",
        "general = 5",
    ] {
        let err = Config::from_toml_str(bad).expect_err("debe fallar");
        assert!(matches!(err, ConfigError::Parse(_)), "{bad}: {err:?}");
        assert!(err.to_string().contains("TOML"), "{err}");
    }
}

#[test]
fn wrong_types_are_parse_errors() {
    for bad in [
        "[lists]\nupdate_interval_hours = \"muchas\"",
        "[lists]\nupdate_interval_hours = -5",
        "[filters]\nenabled = \"sí\"",
        "[privacy]\nreferrer_policy = \"no-existe\"",
        "[privacy]\nclient_hints = \"quizá\"",
        "[privacy]\nextra_params = \"uno\"",
        "[lists]\nupdate_interval_hours = 1.5",
    ] {
        let err = Config::from_toml_str(bad).expect_err("debe fallar");
        assert!(matches!(err, ConfigError::Parse(_)), "{bad}: {err:?}");
    }
}

#[test]
fn privacy_enum_kebab_case_values() {
    let cases = [
        ("off", ReferrerPolicy::Off),
        ("cross-origin-strict", ReferrerPolicy::CrossOriginStrict),
        ("same-origin", ReferrerPolicy::SameOrigin),
        ("strip-all", ReferrerPolicy::StripAll),
    ];
    for (raw, expected) in cases {
        let text = format!("[privacy]\nreferrer_policy = \"{raw}\"");
        let cfg = Config::from_toml_str(&text).expect("referrer policy válida");
        assert_eq!(cfg.privacy.referrer_policy, expected);
        assert!(cfg
            .to_toml_string()
            .expect("ser")
            .contains(&format!("referrer_policy = \"{raw}\"")));
    }
    let cases = [
        ("allow", ClientHintsMode::Allow),
        ("minimize", ClientHintsMode::Minimize),
        ("disable", ClientHintsMode::Disable),
    ];
    for (raw, expected) in cases {
        let text = format!("[privacy]\nclient_hints = \"{raw}\"");
        let cfg = Config::from_toml_str(&text).expect("client hints válido");
        assert_eq!(cfg.privacy.client_hints, expected);
        assert!(cfg
            .to_toml_string()
            .expect("ser")
            .contains(&format!("client_hints = \"{raw}\"")));
    }
}

// ---------------------------------------------------------------------------
// load
// ---------------------------------------------------------------------------

#[test]
fn load_missing_file_returns_default() {
    let tmp = TempDir::new("missing");
    let cfg = Config::load(&tmp.path().join("no-existe.toml")).expect("no debe fallar");
    assert_eq!(cfg, Config::default());
    // Tampoco debe crear el archivo.
    assert!(!tmp.path().join("no-existe.toml").exists());
}

#[test]
fn load_existing_file_and_load_does_not_validate() {
    let tmp = TempDir::new("load");
    let path = tmp.path().join("config.toml");
    std::fs::write(
        &path,
        "[lists]\nupdate_interval_hours = 99999\n[general]\ntheme = \"inventado\"\n",
    )
    .expect("escribir");

    let mut cfg = Config::load(&path).expect("cargar");
    // load no valida: los valores inválidos llegan tal cual.
    assert_eq!(cfg.lists.update_interval_hours, 99999);
    assert_eq!(cfg.general.theme, "inventado");

    // validate los corrige y avisa.
    let warnings = cfg.validate().expect_err("debe avisar");
    assert_eq!(cfg.lists.update_interval_hours, 720);
    assert_eq!(cfg.general.theme, "kuruf-dark");
    assert_eq!(warnings.len(), 2);
}

#[test]
fn load_invalid_toml_is_parse_error() {
    let tmp = TempDir::new("loadbad");
    let path = tmp.path().join("config.toml");
    std::fs::write(&path, "[privacy\nsend_gpc = false\n").expect("escribir");
    let err = Config::load(&path).expect_err("debe fallar");
    assert!(matches!(err, ConfigError::Parse(_)), "{err:?}");
}

#[test]
fn load_directory_is_io_error() {
    let tmp = TempDir::new("loaddir");
    let err = Config::load(tmp.path()).expect_err("un directorio no es un TOML");
    assert!(matches!(err, ConfigError::Io(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// save
// ---------------------------------------------------------------------------

#[test]
fn save_creates_dirs_and_roundtrips() {
    let tmp = TempDir::new("save");
    let path = tmp.path().join("a").join("b").join("config.toml");
    let cfg = sample_custom_config(tmp.path());

    cfg.save(&path).expect("guardar");
    assert!(path.exists());
    assert_eq!(Config::load(&path).expect("cargar"), cfg);
}

#[test]
fn save_twice_overwrites_and_cleans_temp_files() {
    let tmp = TempDir::new("save2");
    let path = tmp.path().join("config.toml");

    let mut cfg = Config::default();
    cfg.save(&path).expect("primer guardado");
    assert_eq!(Config::load(&path).expect("cargar 1"), cfg);

    // Segundo guardado sobre el mismo archivo (en Windows std::fs::rename falla si el
    // destino existe; save debe resolverlo).
    cfg.general.locale = "gl".to_string();
    cfg.proxy.listen = "127.0.0.1:9000".to_string();
    cfg.lists.update_interval_hours = 12;
    cfg.save(&path).expect("segundo guardado");
    assert_eq!(Config::load(&path).expect("cargar 2"), cfg);

    // Contenido actualizado y sin archivos temporales sueltos.
    let text = std::fs::read_to_string(&path).expect("leer");
    assert!(text.contains("locale = \"gl\""));
    assert!(text.contains("127.0.0.1:9000"));
    let entries: Vec<String> = std::fs::read_dir(tmp.path())
        .expect("listar")
        .map(|e| {
            e.expect("entrada")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(entries, vec!["config.toml".to_string()]);
}

#[test]
fn save_three_times_in_a_row() {
    let tmp = TempDir::new("save3");
    let path = tmp.path().join("cfg.toml");
    for i in 0..3u32 {
        let mut cfg = Config::default();
        cfg.lists.update_interval_hours = 10 + i;
        cfg.save(&path).expect("guardar");
        let loaded = Config::load(&path).expect("cargar");
        assert_eq!(loaded.lists.update_interval_hours, 10 + i);
    }
}

// ---------------------------------------------------------------------------
// validate
// ---------------------------------------------------------------------------

#[test]
fn validate_clean_config_is_ok() {
    let mut cfg = Config::default();
    assert_eq!(cfg.validate(), Ok(()));
    assert_eq!(cfg, Config::default());
}

#[test]
fn validate_interval_clamps_to_range() {
    for (input, expected) in [(0u32, 1u32), (721, 720), (100_000, 720)] {
        let mut cfg = Config::default();
        cfg.lists.update_interval_hours = input;
        let warnings = cfg.validate().expect_err("debe avisar");
        assert_eq!(cfg.lists.update_interval_hours, expected);
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0].contains("update_interval_hours"),
            "{warnings:?}"
        );
    }
    for valid in [1u32, 24, 720] {
        let mut cfg = Config::default();
        cfg.lists.update_interval_hours = valid;
        assert_eq!(cfg.validate(), Ok(()));
        assert_eq!(cfg.lists.update_interval_hours, valid);
    }
}

#[test]
fn validate_theme() {
    for valid in ["kuruf-dark", "kuruf-light", "system"] {
        let mut cfg = Config::default();
        cfg.general.theme = valid.to_string();
        assert_eq!(cfg.validate(), Ok(()), "{valid}");
        assert_eq!(cfg.general.theme, valid);
    }
    for invalid in ["", "dark", "Kuruf-Light", "system ", "neon"] {
        let mut cfg = Config::default();
        cfg.general.theme = invalid.to_string();
        let warnings = cfg.validate().expect_err("tema inválido");
        assert_eq!(cfg.general.theme, "kuruf-dark", "{invalid}");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("theme"), "{warnings:?}");
    }
}

#[test]
fn validate_locale() {
    for valid in ["es", "en", "es-ES", "pt_BR"] {
        let mut cfg = Config::default();
        cfg.general.locale = valid.to_string();
        assert_eq!(cfg.validate(), Ok(()), "{valid}");
        assert_eq!(cfg.general.locale, valid);
    }
    for invalid in ["", "   ", "\t\n"] {
        let mut cfg = Config::default();
        cfg.general.locale = invalid.to_string();
        let warnings = cfg.validate().expect_err("locale vacío");
        assert_eq!(cfg.general.locale, "es");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("locale"), "{warnings:?}");
    }
}

#[test]
fn validate_proxy_listen() {
    for valid in [
        "127.0.0.1:8787",
        "0.0.0.0:1",
        "[::1]:8080",
        "192.168.1.10:65535",
    ] {
        let mut cfg = Config::default();
        cfg.proxy.listen = valid.to_string();
        assert_eq!(cfg.validate(), Ok(()), "{valid}");
        assert_eq!(cfg.proxy.listen, valid);
    }
    for invalid in [
        "",
        "localhost:8787",
        "127.0.0.1",
        "127.0.0.1:99999",
        "no es una dirección",
        "127.0.0.1:8787 ",
    ] {
        let mut cfg = Config::default();
        cfg.proxy.listen = invalid.to_string();
        let warnings = cfg.validate().expect_err("listen inválido");
        assert_eq!(cfg.proxy.listen, "127.0.0.1:8787", "{invalid}");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("listen"), "{warnings:?}");
    }
}

#[test]
fn validate_lists_enabled_dedupes_and_cleans() {
    let mut cfg = Config::default();
    cfg.lists.enabled = vec![
        "easylist".into(),
        "".into(),
        "   ".into(),
        "easylist".into(),
        " pgl ".into(),
        "pgl".into(),
        "urlhaus".into(),
        "\t".into(),
        "pgl".into(),
    ];
    let warnings = cfg.validate().expect_err("hay correcciones");
    assert_eq!(
        cfg.lists.enabled,
        vec![
            "easylist".to_string(),
            "pgl".to_string(),
            "urlhaus".to_string()
        ]
    );
    // Un aviso por: recortes (1: " pgl "), vacíos (3), duplicados (3).
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("recortaron")));
    assert!(warnings.iter().any(|w| w.contains("vacío")));
    assert!(warnings.iter().any(|w| w.contains("duplicado")));

    // Idempotente: segunda pasada limpia.
    assert_eq!(cfg.validate(), Ok(()));
}

#[test]
fn validate_lists_enabled_all_empty_is_ok_result_with_empty_list() {
    let mut cfg = Config::default();
    cfg.lists.enabled = vec!["".into(), "  ".into()];
    let warnings = cfg.validate().expect_err("avisos");
    assert!(cfg.lists.enabled.is_empty());
    assert_eq!(warnings.len(), 1);
    assert_eq!(cfg.validate(), Ok(()));
}

#[test]
fn validate_accumulates_all_warnings() {
    let mut cfg = Config::default();
    cfg.general.locale = "".into();
    cfg.general.theme = "neon".into();
    cfg.proxy.listen = "localhost:1".into();
    cfg.lists.update_interval_hours = 0;
    cfg.lists.enabled = vec!["".into(), "easylist".into(), "easylist".into()];

    let warnings = cfg.validate().expect_err("todo inválido");
    // locale, theme, listen, intervalo, vacío, duplicado => 6 avisos.
    assert_eq!(warnings.len(), 6, "{warnings:?}");
    assert_eq!(cfg.general.locale, "es");
    assert_eq!(cfg.general.theme, "kuruf-dark");
    assert_eq!(cfg.proxy.listen, "127.0.0.1:8787");
    assert_eq!(cfg.lists.update_interval_hours, 1);
    assert_eq!(cfg.lists.enabled, vec!["easylist".to_string()]);
    assert_eq!(cfg.validate(), Ok(()));
}

// ---------------------------------------------------------------------------
// Rutas
// ---------------------------------------------------------------------------

#[test]
fn data_dirs_with_explicit_storage_dir() {
    let tmp = TempDir::new("paths");
    let base = tmp.path().join("datos");
    let mut cfg = Config::default();
    cfg.storage.data_dir = Some(base.to_string_lossy().into_owned());

    assert_eq!(cfg.data_dir(), base);
    assert_eq!(cfg.lists_dir(), base.join("lists"));
    assert_eq!(cfg.profile_dir(), base.join("profile"));
    assert_eq!(cfg.ca_dir(), base.join("ca"));
}

#[test]
fn ca_dir_can_be_overridden() {
    let tmp = TempDir::new("ca");
    let data = tmp.path().join("datos");
    let ca = tmp.path().join("certificados");
    let mut cfg = Config::default();
    cfg.storage.data_dir = Some(data.to_string_lossy().into_owned());
    cfg.proxy.ca_dir = Some(ca.to_string_lossy().into_owned());

    assert_eq!(cfg.ca_dir(), ca);
    assert_eq!(cfg.data_dir(), data);
    assert_eq!(cfg.lists_dir(), data.join("lists"));
    assert_eq!(cfg.profile_dir(), data.join("profile"));
}

#[test]
fn empty_storage_and_ca_fall_back_to_defaults() {
    let mut cfg = Config::default();
    let expected = Config::default_data_dir();
    assert_eq!(cfg.data_dir(), expected);
    assert_eq!(cfg.lists_dir(), expected.join("lists"));
    assert_eq!(cfg.profile_dir(), expected.join("profile"));
    assert_eq!(cfg.ca_dir(), expected.join("ca"));

    cfg.storage.data_dir = Some(String::new());
    cfg.proxy.ca_dir = Some("   ".to_string());
    assert_eq!(cfg.data_dir(), expected);
    assert_eq!(cfg.ca_dir(), expected.join("ca"));
}

#[test]
fn default_config_path_is_under_default_data_dir() {
    let p = Config::default_config_path();
    assert_eq!(p, Config::default_data_dir().join("config.toml"));
    assert_eq!(p.file_name(), Some(std::ffi::OsStr::new("config.toml")));
    assert!(p.is_absolute() || p.starts_with("."));
}
