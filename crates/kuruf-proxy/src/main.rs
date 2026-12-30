// SPDX-License-Identifier: GPL-3.0-or-later
//! Binario `kuruf-proxy`: arranca el proxy local de Kürüf con la configuración y las
//! listas en caché.
//!
//! Carga `Config` (de `--config` o de la ruta por defecto), arma el escudo igual que la
//! CLI (listas activas desde `ListStore` en `config.lists_dir()` + lista interna vía
//! `Shield::from_config_with_internal`) y llama a `kuruf_proxy::run`.

#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use kuruf_engine::{Config, Shield};
use kuruf_lists::{ListStore, INTERNAL_ID};
use kuruf_proxy::{ensure_ca, run, ProxyOptions};

/// Proxy local HTTP/HTTPS con MITM que aplica el escudo Kürüf a cualquier Chromium.
#[derive(Parser, Debug)]
#[command(name = "kuruf-proxy", version, about)]
struct Cli {
    /// Ruta del archivo de configuración (por defecto: la del perfil de usuario)
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,

    /// Dirección de escucha (por defecto: `[proxy].listen` de la configuración)
    #[arg(long, value_name = "ADDR")]
    listen: Option<SocketAddr>,

    /// No inyectar CSS cosmético en las páginas HTML
    #[arg(long)]
    no_cosmetics: bool,

    /// No inyectar scriptlets/JS en las páginas HTML
    #[arg(long)]
    no_scriptlets: bool,

    /// Directorio de la CA local (por defecto: `[proxy].ca_dir` o `<data_dir>/ca`)
    #[arg(long, value_name = "PATH")]
    ca_dir: Option<PathBuf>,

    /// Imprime las rutas de la CA y su hash SPKI y sale (crea la CA si no existe)
    #[arg(long)]
    print_ca: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run_cli(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli(cli: Cli) -> Result<(), String> {
    let config_path = cli
        .config
        .clone()
        .unwrap_or_else(Config::default_config_path);
    let mut config = Config::load(&config_path)
        .map_err(|e| format!("no se pudo leer {}: {e}", config_path.display()))?;
    // Corrige valores fuera de rango (listen, tema, ...) en memoria, sin guardar.
    let _ = config.validate();
    let ca_dir = cli.ca_dir.clone().unwrap_or_else(|| config.ca_dir());

    if cli.print_ca {
        let info = ensure_ca(&ca_dir).map_err(|e| e.to_string())?;
        println!("CA: {}", info.cert_path.display());
        println!("Clave: {}", info.key_path.display());
        println!("Huella SHA-256: {}", info.fingerprint_sha256);
        println!("SPKI SHA-256 (base64): {}", info.spki_sha256_base64);
        println!(
            "--ignore-certificate-errors-spki-list={}",
            info.spki_sha256_base64
        );
        return Ok(());
    }

    let listen = match cli.listen {
        Some(addr) => addr,
        None => config
            .proxy
            .listen
            .parse::<SocketAddr>()
            .map_err(|e| format!("[proxy].listen inválido ('{}'): {e}", config.proxy.listen))?,
    };

    let options = ProxyOptions {
        listen,
        inject_cosmetics: config.proxy.inject_cosmetics && !cli.no_cosmetics,
        inject_scriptlets: config.proxy.inject_scriptlets && !cli.no_scriptlets,
        ca_dir,
    };

    let lists = load_cached_lists(&config);
    let shield = Arc::new(Shield::from_config_with_internal(&config, &lists));
    run(shield, options).map_err(|e| e.to_string())
}

/// Ids activos según la configuración (enabled + suscripciones extra), sin duplicados.
fn active_list_ids(config: &Config) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in config
        .lists
        .enabled
        .iter()
        .chain(config.lists.extra_subscriptions.iter().map(|s| &s.id))
    {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// Carga los textos de las listas activas desde la caché (`config.lists_dir()`),
/// saltándose la lista interna (la añade `Shield::from_config_with_internal`).
/// Avisa por stderr de las listas activas que no están en caché.
fn load_cached_lists(config: &Config) -> Vec<(String, String)> {
    let store = ListStore::new(config.lists_dir());
    let mut lists: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for id in active_list_ids(config) {
        if id == INTERNAL_ID {
            continue;
        }
        match store.snapshot(&id) {
            Some(snapshot) => lists.push((id, snapshot.text)),
            None => missing.push(id),
        }
    }
    if config.filters.enabled && !missing.is_empty() {
        eprintln!(
            "aviso: listas activas sin caché (se ignoran): {}. Ejecuta `kuruf lists update`.",
            missing.join(", ")
        );
    }
    lists
}
