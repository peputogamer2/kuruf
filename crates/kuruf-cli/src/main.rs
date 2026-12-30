// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf — CLI de Kürüf
//!
//! Sirve para probar el escudo contra URLs, inspeccionar la inyección cosmética,
//! gestionar listas de filtros y la configuración, y lanzar el proxy local.

use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, Parser, Subcommand};
use kuruf_config::Config;
use kuruf_engine::{RequestType, Shield, ShieldRequest, ShieldVerdict, VerdictAction};
use kuruf_lists::{update_lists, Catalog, Fetcher, ListStore, UpdateReport, INTERNAL_ID};

const ABOUT: &str = "Kürüf — navegación privada, rápida y ligera. El viento no deja rastro.";

#[derive(Parser, Debug)]
#[command(name = "kuruf", version, about = ABOUT, disable_help_subcommand = true)]
struct Cli {
    /// Ruta del archivo de configuración (por defecto: la del perfil de usuario)
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Evalúa una o más URLs contra el escudo (red + privacidad)
    Check(CheckArgs),
    /// Muestra qué CSS/JS inyectaría el escudo en una página
    Cosmetic(CosmeticArgs),
    /// Gestiona el catálogo, la caché y las actualizaciones de listas
    Lists(ListsArgs),
    /// Muestra, crea o valida la configuración
    Config(ConfigArgs),
    /// Lanza el proxy local HTTP/HTTPS (MITM) que aplica el escudo Kürüf
    Proxy(ProxyArgs),
    /// Muestra la versión y la licencia
    Version,
}

#[derive(Args, Debug)]
struct ProxyArgs {
    /// Dirección local donde escuchar (por defecto, la de la config: 127.0.0.1:8787)
    #[arg(long, value_name = "ADDR")]
    listen: Option<String>,

    /// No inyectar CSS cosmético en las páginas
    #[arg(long)]
    no_cosmetics: bool,

    /// No inyectar JS de página (scriptlets / procedurales / hardening)
    #[arg(long)]
    no_scriptlets: bool,

    /// Directorio del CA local (por defecto: <data_dir>/ca)
    #[arg(long, value_name = "DIR")]
    ca_dir: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct ListSourceArgs {
    /// Lista de filtros propia con formato ID=RUTA (repetible). Si se indica, se usan
    /// solo estas listas (más la interna salvo --no-internal).
    #[arg(long = "list", value_name = "ID=RUTA")]
    lists: Vec<String>,

    /// No añadir la lista interna de Kürüf
    #[arg(long)]
    no_internal: bool,

    /// No avisar por stderr si faltan listas en caché
    #[arg(long)]
    quiet: bool,
}

#[derive(Args, Debug)]
struct CheckArgs {
    #[command(flatten)]
    source: ListSourceArgs,

    /// URL de la página que origina la petición (para $domain, $third-party y Referer)
    #[arg(long, value_name = "URL")]
    doc: Option<String>,

    /// Tipo de recurso: document, subdocument, stylesheet, script, image, font, media,
    /// xhr, websocket, ping, other
    #[arg(long = "type", default_value = "document", value_name = "TIPO")]
    req_type: String,

    /// Método HTTP
    #[arg(long, default_value = "GET")]
    method: String,

    /// Cabecera entrante "Nombre: valor" (repetible)
    #[arg(long = "header", value_name = "NOMBRE:VALOR")]
    headers: Vec<String>,

    /// Reglas dinámicas que sustituyen a las de la config (formato "My rules" de uBO,
    /// separadas por ';' o saltos de línea)
    #[arg(long, value_name = "REGLAS")]
    dynamic: Option<String>,

    /// Sitio de confianza extra (host o URL; repetible)
    #[arg(long = "trust", value_name = "HOST")]
    trust: Vec<String>,

    /// Salida en JSON
    #[arg(long)]
    json: bool,

    /// URLs a evaluar
    #[arg(required = true, value_name = "URL")]
    urls: Vec<String>,
}

#[derive(Args, Debug)]
struct CosmeticArgs {
    #[command(flatten)]
    source: ListSourceArgs,

    /// Imprimir también el JS completo que se inyectaría
    #[arg(long)]
    js: bool,

    /// Salida en JSON
    #[arg(long)]
    json: bool,

    /// URL de la página
    #[arg(value_name = "URL")]
    url: String,
}

#[derive(Args, Debug)]
struct ListsArgs {
    #[command(subcommand)]
    cmd: ListsCmd,
}

#[derive(Subcommand, Debug)]
enum ListsCmd {
    /// Lista el catálogo (marcando activas y presentes en caché)
    List,
    /// Descarga y actualiza las listas activas (o las indicadas con --only)
    Update(UpdateArgs),
    /// Estado detallado de la caché de listas
    Status,
    /// Imprime el directorio de listas
    Path,
    /// Activa una lista en la configuración
    Enable { id: String },
    /// Desactiva una lista en la configuración
    Disable { id: String },
}

#[derive(Args, Debug)]
struct UpdateArgs {
    /// Actualizar solo estas listas (repetible); por defecto, las activas en la config
    #[arg(long = "only", value_name = "ID")]
    only: Vec<String>,

    /// Tiempo máximo por descarga en segundos
    #[arg(long, default_value_t = 30)]
    timeout: u64,
}

#[derive(Args, Debug)]
struct ConfigArgs {
    #[command(subcommand)]
    cmd: ConfigCmd,
}

#[derive(Subcommand, Debug)]
enum ConfigCmd {
    /// Imprime la ruta del archivo de configuración
    Path,
    /// Crea la configuración por defecto
    Init {
        /// Sobrescribir si ya existe
        #[arg(long)]
        force: bool,
    },
    /// Muestra la configuración efectiva en TOML
    Show,
    /// Valida y corrige la configuración
    Validate,
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

fn config_path(cli_config: &Option<PathBuf>) -> PathBuf {
    cli_config
        .clone()
        .unwrap_or_else(Config::default_config_path)
}

fn load_config(cli_config: &Option<PathBuf>) -> Result<Config, String> {
    let path = config_path(cli_config);
    let mut cfg =
        Config::load(&path).map_err(|e| format!("no se pudo leer {}: {e:?}", path.display()))?;
    let _ = cfg.validate();
    Ok(cfg)
}

fn full_catalog(cfg: &Config) -> Catalog {
    let extra: Vec<(String, String, String)> = cfg
        .lists
        .extra_subscriptions
        .iter()
        .map(|s| (s.id.clone(), s.title.clone(), s.url.clone()))
        .collect();
    Catalog::builtin().with_extra(&extra)
}

/// Ids activos según la configuración (enabled + suscripciones extra), sin duplicados.
fn active_list_ids(cfg: &Config) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in cfg
        .lists
        .enabled
        .iter()
        .chain(cfg.lists.extra_subscriptions.iter().map(|s| &s.id))
    {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// Carga los textos de listas activas desde la caché. Devuelve (listas, ids faltantes).
fn load_cached_lists(cfg: &Config) -> (Vec<(String, String)>, Vec<String>) {
    let store = ListStore::new(cfg.lists_dir());
    let mut lists: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for id in active_list_ids(cfg) {
        if id == INTERNAL_ID {
            continue; // el escudo la añade siempre
        }
        match store.snapshot(&id) {
            Some(snap) => lists.push((id, snap.text)),
            None => missing.push(id),
        }
    }
    (lists, missing)
}

/// Carga listas desde `--list ID=RUTA`.
fn load_manual_lists(specs: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut lists = Vec::new();
    for spec in specs {
        let (id, path) = spec
            .split_once('=')
            .ok_or_else(|| format!("--list espera ID=RUTA, recibido: {spec}"))?;
        let id = id.trim();
        if id.is_empty() {
            return Err(format!("--list con id vacío: {spec}"));
        }
        let text = fs::read_to_string(path)
            .map_err(|e| format!("no se pudo leer la lista '{id}' en {path}: {e}"))?;
        lists.push((id.to_string(), text));
    }
    Ok(lists)
}

struct PreparedShield {
    shield: Shield,
    loaded_lists: Vec<String>,
    missing_lists: Vec<String>,
}

fn prepare_shield(
    cfg: &Config,
    source: &ListSourceArgs,
    extra_dynamic: Option<&str>,
    extra_trust: &[String],
) -> Result<PreparedShield, String> {
    let mut effective = cfg.clone();
    if let Some(dyn_rules) = extra_dynamic {
        effective.filters.dynamic_rules = dyn_rules
            .split([';', '\n'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    effective
        .filters
        .trusted_sites
        .extend(extra_trust.iter().cloned());

    if !source.lists.is_empty() {
        let lists = load_manual_lists(&source.lists)?;
        let loaded = lists.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
        let shield = if source.no_internal {
            Shield::from_config(&effective, &lists)
        } else {
            Shield::from_config_with_internal(&effective, &lists)
        };
        return Ok(PreparedShield {
            shield,
            loaded_lists: loaded,
            missing_lists: Vec::new(),
        });
    }

    let (lists, missing) = load_cached_lists(&effective);
    let mut loaded: Vec<String> = lists.iter().map(|(id, _)| id.clone()).collect();
    if !source.no_internal && effective.filters.enabled {
        loaded.push(INTERNAL_ID.to_string());
    }
    let shield = if source.no_internal {
        Shield::from_config(&effective, &lists)
    } else {
        Shield::from_config_with_internal(&effective, &lists)
    };
    Ok(PreparedShield {
        shield,
        loaded_lists: loaded,
        missing_lists: missing,
    })
}

fn parse_headers(raw: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for h in raw {
        let (name, value) = h
            .split_once(':')
            .ok_or_else(|| format!("--header espera 'Nombre: valor', recibido: {h}"))?;
        out.push((name.trim().to_string(), value.trim().to_string()));
    }
    Ok(out)
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn human_age(unix: u64) -> String {
    let now = now_unix();
    if unix == 0 || unix > now {
        return "fecha desconocida".to_string();
    }
    let d = now - unix;
    if d < 60 {
        format!("hace {d} s")
    } else if d < 3600 {
        format!("hace {} min", d / 60)
    } else if d < 86_400 {
        format!("hace {} h", d / 3600)
    } else {
        format!("hace {} días", d / 86_400)
    }
}

fn human_bytes(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KiB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MiB", n as f64 / (1024.0 * 1024.0))
    }
}

fn print_notice(msg: &str) {
    eprintln!("aviso: {msg}");
}

// ---------------------------------------------------------------------------
// check
// ---------------------------------------------------------------------------

fn action_label(v: &ShieldVerdict) -> &'static str {
    match v.action {
        VerdictAction::Allow => "PERMITIDA",
        VerdictAction::Block => "BLOQUEADA",
        VerdictAction::Redirect => "REDIRIGIDA",
    }
}

fn cmd_check(cli_config: &Option<PathBuf>, args: CheckArgs) -> Result<(), String> {
    let cfg = load_config(cli_config)?;
    let req_type = RequestType::from_name(&args.req_type);
    let headers = parse_headers(&args.headers)?;
    let prepared = prepare_shield(&cfg, &args.source, args.dynamic.as_deref(), &args.trust)?;

    if !args.source.quiet && args.source.lists.is_empty() {
        if !prepared.missing_lists.is_empty() {
            print_notice(&format!(
                "listas sin caché (se ignoran): {}. Ejecuta `kuruf lists update`.",
                prepared.missing_lists.join(", ")
            ));
        }
        if cfg.filters.enabled
            && !args.source.no_internal
            && prepared.missing_lists.is_empty()
            && prepared.loaded_lists.len() <= 1
        {
            print_notice("no hay listas en caché; solo se usa la lista interna. Ejecuta `kuruf lists update`.");
        }
    }

    let mut results: Vec<(&str, ShieldVerdict)> = Vec::new();
    for url in &args.urls {
        let req = ShieldRequest {
            url: url.clone(),
            document_url: args.doc.clone(),
            request_type: req_type,
            method: args.method.clone(),
            headers: headers.clone(),
        };
        let verdict = prepared.shield.check(&req);
        results.push((url.as_str(), verdict));
    }

    if args.json {
        let arr: Vec<serde_json::Value> = results
            .iter()
            .map(|(url, v)| {
                serde_json::json!({
                    "input": url,
                    "url": v.url,
                    "action": v.action,
                    "blocked": v.is_blocked(),
                    "blocked_by": v.blocked_by,
                    "redirect": v.redirect,
                    "trusted_site": v.trusted_site,
                    "csp": v.csp,
                    "matched": v.matched,
                    "changes": v.changes,
                    "headers": v.headers,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "results": arr }))
                .map_err(|e| e.to_string())?
        );
        return Ok(());
    }

    println!(
        "Kürüf — {} lista(s) cargada(s){}",
        prepared.loaded_lists.len(),
        if prepared.loaded_lists.is_empty() {
            String::new()
        } else {
            format!(": {}", prepared.loaded_lists.join(", "))
        }
    );
    for (original, v) in &results {
        println!("\n{original}");
        let code = match v.action {
            VerdictAction::Allow => "allow",
            VerdictAction::Block => "block",
            VerdictAction::Redirect => "redirect",
        };
        let mut head = format!("  → {} ({code})", action_label(v));
        if let Some(by) = &v.blocked_by {
            head.push_str(&format!("  por: {by}"));
        }
        if v.trusted_site {
            head.push_str("  [sitio de confianza]");
        }
        println!("{head}");
        if let Some(res) = &v.redirect {
            println!("  recurso neutered: {res}");
        }
        if v.url != *original {
            println!("  URL saneada: {}", v.url);
        }
        if !v.csp.is_empty() {
            println!("  CSP a aplicar: {}", v.csp.join(" | "));
        }
        if !v.matched.is_empty() {
            println!("  filtros coincidentes ({}):", v.matched.len());
            for m in v.matched.iter().take(12) {
                println!("    - [{}] {}", m.list_id, m.text);
            }
            if v.matched.len() > 12 {
                println!("    … y {} más", v.matched.len() - 12);
            }
        }
        if !v.changes.is_empty() {
            println!("  cambios: {}", v.changes.join("; "));
        }
        let mut hdrs: Vec<String> = v
            .headers
            .iter()
            .filter(|(k, _)| {
                let k = k.to_ascii_lowercase();
                k == "sec-gpc" || k == "dnt" || k == "referer"
            })
            .map(|(k, val)| format!("{k}: {val}"))
            .collect();
        hdrs.sort();
        if !hdrs.is_empty() && !v.is_blocked() {
            println!("  cabeceras destacadas: {}", hdrs.join(" | "));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// cosmetic
// ---------------------------------------------------------------------------

fn cmd_cosmetic(cli_config: &Option<PathBuf>, args: CosmeticArgs) -> Result<(), String> {
    let cfg = load_config(cli_config)?;
    let prepared = prepare_shield(&cfg, &args.source, None, &[])?;
    if !args.source.quiet && args.source.lists.is_empty() && !prepared.missing_lists.is_empty() {
        print_notice(&format!(
            "listas sin caché (se ignoran): {}. Ejecuta `kuruf lists update`.",
            prepared.missing_lists.join(", ")
        ));
    }
    let injection = prepared.shield.page_injection(&args.url);
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&injection).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!("Página: {}", args.url);
    println!(
        "  estado: {}",
        if injection.trusted {
            "SITIO DE CONFIANZA / filtrado desactivado (solo hardening de privacidad)"
        } else {
            "filtrado activo"
        }
    );
    println!(
        "  ocultar: {} selectores | procedurales: {} | scriptlets: {} | filtros HTML: {}",
        injection.counts.hide,
        injection.counts.procedural,
        injection.counts.scriptlets,
        injection.counts.html
    );
    println!("  CSS ({} bytes):", injection.css.len());
    if injection.css.is_empty() {
        println!("    (vacío)");
    } else {
        for line in injection.css.lines().take(20) {
            println!("    {line}");
        }
        if injection.css.lines().count() > 20 {
            println!("    …");
        }
    }
    println!("  JS ({} bytes)", injection.js.len());
    if args.js {
        println!("{}", injection.js);
    } else if !injection.js.is_empty() {
        println!("    (usa --js para verlo completo)");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// lists
// ---------------------------------------------------------------------------

fn cmd_lists(cli_config: &Option<PathBuf>, args: ListsArgs) -> Result<(), String> {
    let cfg = load_config(cli_config)?;
    let catalog = full_catalog(&cfg);
    let store = ListStore::new(cfg.lists_dir());
    let active = active_list_ids(&cfg);

    match args.cmd {
        ListsCmd::List => {
            println!(
                "{:<20} {:<7} {:<7} {:<9} {}",
                "ID", "ACTIVA", "CACHÉ", "TAMAÑO", "TÍTULO"
            );
            for entry in catalog.entries() {
                let is_active = active.contains(&entry.id);
                let snap = store.snapshot(&entry.id);
                let cached = if snap.is_some() { "sí" } else { "no" };
                let size = snap
                    .as_ref()
                    .map(|s| human_bytes(s.meta.bytes))
                    .unwrap_or_else(|| "-".to_string());
                println!(
                    "{:<20} {:<7} {:<7} {:<9} {}",
                    entry.id,
                    if is_active { "sí" } else { "no" },
                    cached,
                    size,
                    entry.title
                );
            }
            println!("\nDirectorio de listas: {}", store.dir().display());
        }
        ListsCmd::Update(u) => {
            let ids: Vec<String> = if !u.only.is_empty() {
                u.only.clone()
            } else {
                active.clone()
            };
            if ids.is_empty() {
                println!("No hay listas activas en la configuración.");
                return Ok(());
            }
            let mut fetcher = Fetcher::new();
            fetcher.timeout_secs = u.timeout.max(1);
            println!(
                "Actualizando {} lista(s) en {} …",
                ids.len(),
                store.dir().display()
            );
            let report: UpdateReport = update_lists(&catalog, &store, &fetcher, &ids);
            if !report.updated.is_empty() {
                println!("  actualizadas: {}", report.updated.join(", "));
            }
            if !report.skipped.is_empty() {
                println!("  omitidas: {}", report.skipped.join(", "));
            }
            for (id, err) in &report.failed {
                eprintln!("  FALLÓ {id}: {err}");
            }
            if !report.failed.is_empty() {
                return Err(format!("{} lista(s) fallaron", report.failed.len()));
            }
        }
        ListsCmd::Status => {
            println!("Directorio de listas: {}", store.dir().display());
            for entry in catalog.entries() {
                let is_active = active.contains(&entry.id);
                match store.snapshot(&entry.id) {
                    Some(snap) => println!(
                        "  {:<20} activa={:<3} {}  {}  {}  sha256={}…  {}",
                        entry.id,
                        if is_active { "sí" } else { "no" },
                        human_bytes(snap.meta.bytes),
                        human_age(snap.meta.fetched_at_unix),
                        if snap.meta.url.is_some() {
                            "remota"
                        } else {
                            "interna"
                        },
                        &snap.meta.sha256[..snap.meta.sha256.len().min(12)],
                        entry.title
                    ),
                    None => println!(
                        "  {:<20} activa={:<3} sin caché  {}",
                        entry.id,
                        if is_active { "sí" } else { "no" },
                        entry.title
                    ),
                }
            }
        }
        ListsCmd::Path => {
            println!("{}", store.dir().display());
        }
        ListsCmd::Enable { id } => {
            if catalog.entry(&id).is_none() {
                return Err(format!(
                    "id desconocido: {id}. Usa `kuruf lists list` para ver el catálogo."
                ));
            }
            let path = config_path(cli_config);
            let mut cfg = cfg;
            if !cfg.lists.enabled.contains(&id) {
                cfg.lists.enabled.push(id.clone());
                cfg.save(&path)
                    .map_err(|e| format!("no se pudo guardar {}: {e:?}", path.display()))?;
            }
            println!("Lista '{id}' activada en {}", path.display());
        }
        ListsCmd::Disable { id } => {
            let path = config_path(cli_config);
            let mut cfg = cfg;
            let before = cfg.lists.enabled.len();
            cfg.lists.enabled.retain(|x| x != &id);
            if cfg.lists.enabled.len() == before {
                println!("La lista '{id}' no estaba activa.");
            } else {
                cfg.save(&path)
                    .map_err(|e| format!("no se pudo guardar {}: {e:?}", path.display()))?;
                println!("Lista '{id}' desactivada en {}", path.display());
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// config
// ---------------------------------------------------------------------------

fn cmd_config(cli_config: &Option<PathBuf>, args: ConfigArgs) -> Result<(), String> {
    let path = config_path(cli_config);
    match args.cmd {
        ConfigCmd::Path => {
            println!("{}", path.display());
            println!(
                "directorio de datos por defecto: {}",
                Config::default_data_dir().display()
            );
        }
        ConfigCmd::Init { force } => {
            if path.exists() && !force {
                return Err(format!(
                    "{} ya existe (usa --force para sobrescribir)",
                    path.display()
                ));
            }
            let cfg = Config::default();
            cfg.save(&path)
                .map_err(|e| format!("no se pudo guardar {}: {e:?}", path.display()))?;
            println!("Configuración creada en {}", path.display());
        }
        ConfigCmd::Show => {
            let cfg = load_config(cli_config)?;
            let toml = cfg
                .to_toml_string()
                .map_err(|e| format!("no se pudo serializar la configuración: {e:?}"))?;
            println!("{}", toml.trim_end());
        }
        ConfigCmd::Validate => {
            let mut cfg = load_config(cli_config)?;
            match cfg.validate() {
                Ok(()) => println!("Configuración válida: {}", path.display()),
                Err(warnings) => {
                    for w in &warnings {
                        println!("  aviso: {w}");
                    }
                    cfg.save(&path)
                        .map_err(|e| format!("no se pudo guardar {}: {e:?}", path.display()))?;
                    println!("Configuración corregida y guardada en {}", path.display());
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// proxy
// ---------------------------------------------------------------------------

fn cmd_proxy(cli_config: &Option<PathBuf>, args: ProxyArgs) -> Result<(), String> {
    let cfg = load_config(cli_config)?;
    let addr_str = args
        .listen
        .clone()
        .unwrap_or_else(|| cfg.proxy.listen.clone());
    let listen: SocketAddr = addr_str
        .parse()
        .map_err(|_| format!("dirección inválida para --listen: '{addr_str}'"))?;
    let ca_dir = args.ca_dir.clone().unwrap_or_else(|| cfg.ca_dir());

    let (lists, missing) = load_cached_lists(&cfg);
    if !missing.is_empty() {
        eprintln!(
            "aviso: listas sin caché (se ignoran): {}. Ejecuta `kuruf lists update`.",
            missing.join(", ")
        );
    }
    let shield = Shield::from_config_with_internal(&cfg, &lists);
    let engine_stats = shield.engine_stats();
    let ca = kuruf_proxy::ensure_ca(&ca_dir).map_err(|e| e.to_string())?;

    let inject_cosmetics = cfg.proxy.inject_cosmetics && !args.no_cosmetics;
    let inject_scriptlets = cfg.proxy.inject_scriptlets && !args.no_scriptlets;

    println!("Kürüf proxy escuchando en http://{listen} (HTTP + HTTPS MITM)");
    println!(
        "  listas cargadas: {} ({} filtros de red, {} cosméticos, {} reglas dinámicas)",
        engine_stats.lists.len(),
        engine_stats.network_filters,
        engine_stats.cosmetic_filters,
        engine_stats.dynamic_rules
    );
    println!(
        "  inyección: CSS={}  JS={}  privacidad={}",
        inject_cosmetics, inject_scriptlets, cfg.privacy.enabled
    );
    println!("  CA local: {}", ca.cert_path.display());
    println!(
        "  SPKI (para --ignore-certificate-errors-spki-list): {}",
        ca.spki_sha256_base64
    );
    println!();
    println!("Para usar Chromium/Chrome/Edge con Kürüf:");
    println!(
        "  chrome --proxy-server=\"http://{listen}\" --user-data-dir=\"%TEMP%\\kuruf-profile\" \\"
    );
    println!(
        "         --ignore-certificate-errors-spki-list=\"{}\"",
        ca.spki_sha256_base64
    );
    println!(
        "  (o instala el CA: certutil -user -addstore Root \"{}\")",
        ca.cert_path.display()
    );
    println!("Pulsa Ctrl+C para detener el proxy.");

    let options = kuruf_proxy::ProxyOptions {
        listen,
        inject_cosmetics,
        inject_scriptlets,
        ca_dir,
    };
    kuruf_proxy::run(Arc::new(shield), options).map_err(|e| e.to_string())
}

fn print_version() {
    println!(
        "Kürüf {} — «El viento no deja rastro»",
        kuruf_engine::VERSION
    );
    println!(
        "Navegador privado, rápido y ligero: Chromium des-Googlificado + escudo propio en Rust."
    );
    println!("Licencia: GPL-3.0-or-later. Sin telemetría, sin Google, sin rastreo.");
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Check(args) => cmd_check(&cli.config, args),
        Command::Cosmetic(args) => cmd_cosmetic(&cli.config, args),
        Command::Lists(args) => cmd_lists(&cli.config, args),
        Command::Config(args) => cmd_config(&cli.config, args),
        Command::Proxy(args) => cmd_proxy(&cli.config, args),
        Command::Version => {
            print_version();
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
