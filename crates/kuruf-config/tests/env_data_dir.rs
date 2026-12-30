// SPDX-License-Identifier: GPL-3.0-or-later
//! Test aislado (único test de este binario) para `KURUF_DATA_DIR`: así no compite con
//! otros tests que lean variables de entorno en paralelo.

use std::path::PathBuf;

use kuruf_config::Config;

#[test]
fn kuruf_data_dir_env_overrides_default_paths() {
    let dir = std::env::temp_dir().join(format!("kuruf-config-env-{}", std::process::id()));
    let expected = PathBuf::from(&dir);

    // Sin variable: no debe ser nuestro directorio (salvo casualidad extrema).
    std::env::remove_var("KURUF_DATA_DIR");
    let without = Config::default_data_dir();

    // Con variable no vacía: manda sobre APPDATA/HOME.
    std::env::set_var("KURUF_DATA_DIR", &dir);
    assert_eq!(Config::default_data_dir(), expected);
    assert_eq!(
        Config::default_config_path(),
        expected.join("config.toml")
    );

    let cfg = Config::default();
    assert_eq!(cfg.data_dir(), expected);
    assert_eq!(cfg.lists_dir(), expected.join("lists"));
    assert_eq!(cfg.profile_dir(), expected.join("profile"));
    assert_eq!(cfg.ca_dir(), expected.join("ca"));
    assert_eq!(cfg.proxy.ca_dir, None);

    // storage.data_dir explícito tiene prioridad sobre la variable de entorno.
    let mut explicit = Config::default();
    let other = dir.join("otro");
    explicit.storage.data_dir = Some(other.to_string_lossy().into_owned());
    assert_eq!(explicit.data_dir(), other);
    assert_eq!(explicit.lists_dir(), other.join("lists"));
    assert_eq!(explicit.profile_dir(), other.join("profile"));
    assert_eq!(explicit.ca_dir(), other.join("ca"));

    // Variable vacía: se ignora, vuelve el comportamiento por defecto.
    std::env::set_var("KURUF_DATA_DIR", "");
    assert_eq!(Config::default_data_dir(), without);

    std::env::remove_var("KURUF_DATA_DIR");
}
