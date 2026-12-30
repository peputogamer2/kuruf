# Agente F — Informe de cierre (`kuruf-ui`)

## Estado

- `cargo test -p kuruf-ui` → **verde** (48 tests, offline, sin ventana, sin red):
  - 23 tests unitarios en la librería (`omnibox`, `history`, `theme`, `widgets`, `settings`, `update`, `newtab`).
  - 24 tests de integración headless en `tests/headless.rs` (se ejecutan con `egui::Context::run_pass`).
  - 1 doctest en `src/lib.rs` (ejemplo de uso sin ventana).
- `cargo build -p kuruf-ui` → **verde** (sin avisos de compilador).
- `cargo doc -p kuruf-ui --no-deps` → **sin avisos** de rustdoc.
- Humo real: el binario `target/debug/kuruf-ui.exe` se arrancó con `--config` en una sesión de
  escritorio Windows (150 % de escalado) y se verificaron visualmente con capturas: página de
  nueva pestaña (aurora, buscador, tiles, tarjetas de estadísticas y «Acerca de Kürüf»), vista
  previa tras pulsar un tile (barra con omnibox en píldora + badge del escudo, pestaña con
  favicon local), panel del escudo abierto desde el badge de la omnibox y desde el botón
  «Abrir panel del escudo», y ventana de Ajustes (secciones laterales, tarjetas, toggles,
  combos). `--help` y argumentos inválidos devuelven los códigos esperados (0 / 2).
- `Cargo.lock` lo actualizó `cargo` al resolver las dependencias nuevas (no se editó a mano).
  Solo se tocaron archivos de `crates/kuruf-ui/**` y este informe.

## Versión de eframe/egui y decisiones de API

- **`eframe = 0.38.1`** y **`egui = 0.38.1`** (la última de crates.io en el momento de la
  tarea), con `default-features = false` y features `["glow", "default_fonts", "clipboard"]`.
  Compila y enlaza en `x86_64-pc-windows-gnu` sin C extra. No se activaron `x11`/`wayland`
  (solo aplican en Linux) ni `wgpu`/`accesskit`/`persistence`.
- Dependencias directas: `kuruf-config`, `kuruf-engine`, `kuruf-lists` (path), `serde 1.0`
  (derive), `serde_json 1.0`, `url 2`, `eframe 0.38.1`. Sin dev-dependencies.
- **Cambios de API de egui 0.38 que afectan al brief** (documentados en el rustdoc):
  - `egui::Context::run` ya no existe: ahora son `run_pass(RawInput, |ctx| …)` y
    `run_ui(RawInput, |ui| …)`. Para conservar la firma pedida
    `pub fn ui(&mut self, ctx: &egui::Context)`, esta obtiene la raíz con
    `ctx.root_ui(|ui| self.render(ui))`. Los tests (y el doctest) llaman
    `ctx.run_pass(input, |ctx| app.ui(ctx))`, que es el equivalente directo de
    `Context::run`; `render(&mut self, ui: &mut egui::Ui)` queda público para hosts que ya
    tengan un `Ui` raíz (es lo que usa `eframe::App::ui`).
  - `eframe::App` ahora implementa `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)`
    (antes `update(&mut self, ctx, frame)`). El binario envuelve `KurufApp` en `NativeApp`.
  - Los paneles (`Panel::top/bottom/right`, `CentralPanel`) se muestran sobre el `&mut Ui` raíz;
    `Window`/`Area` siguen tomando `&Context`.
  - `TextEdit::frame` recibe un `Frame` (se usa `Frame::new()` para el campo sin borde dentro de
    la píldora), `ScrollArea::id_salt`, `ScrollStyle` flotante por defecto, `Id::unique` /
    `IdSalt` en lugar de `Id::new` (deprecado).
  - En tests sin backend gráfico, `FullOutput` incluye un `TexturesDelta` (atlas de fuentes) que
    egui 0.38 exige descartar explícitamente (`output.textures_delta.clear()`); el helper
    `frame()` de los tests y el doctest ya lo hacen.
- Se valoró bajar a una versión anterior para conservar `Context::run`, pero 0.38.1 compila
  bien en este target y la adaptación es pequeña; se mantiene la última estable.

## Archivos (solo `crates/kuruf-ui/**` y este informe)

- `crates/kuruf-ui/Cargo.toml` — manifiesto de lib `kuruf_ui` + bin `kuruf-ui`.
- `crates/kuruf-ui/src/lib.rs` — `KurufApp`, estado, lógica de navegación/pestañas/escudo/
  ajustes/historial/listas, acciones, rustdoc público, constantes (`APP_NAME`, `TAGLINE`,
  `VERSION`, `THEME_*`, `SEARCH_*`), re-exportaciones (`Config`, `Shield`, `egui`, tipos).
- `crates/kuruf-ui/src/main.rs` — bin `kuruf-ui`: `eframe::run_native`, ventana 1280×800
  (mínimo 900×600), título «Kürüf», icono procedural (escudo celeste 64×64), `--config RUTA` /
  `--config=RUTA` / `--help`.
- `crates/kuruf-ui/src/omnibox.rs` — normalización de la omnibox (URL vs dominio vs búsqueda en
  DuckDuckGo), `search_url`, `host_of`, `title_for_url`, `normalize_site_entry`,
  `host_matches_site`, `short_url_label`.
- `crates/kuruf-ui/src/history.rs` — `HistoryEntry`, `HistoryStore` (persistencia local en
  `<data_dir>/history.json`, máx. 500, tolerante a errores), `now_unix`, `format_relative`,
  `format_age_compact`, `format_date`.
- `crates/kuruf-ui/src/tabs.rs` — `Tab`, `TabContent` (`NewTab` / `Preview(PreviewState)` +
  documentación del punto de integración `WebContents` del fork), `Location`, `InjectionSummary`,
  `BlockTestResult`, `TRACKER_TESTS`, `build_preview`, `ShieldOverview`, `shield_overview`.
- `crates/kuruf-ui/src/theme.rs` — paletas y `egui::Visuals` de `kuruf-dark` / `kuruf-light`,
  `Palette`, `apply(ctx, tema)`, `resolve_dark`, `clear_color`.
- `crates/kuruf-ui/src/widgets.rs` — iconos vectoriales propios (sin fuentes de iconos ni
  recursos), `icon_button` con hover circular animado, `switch` animado, `badge`, `card`,
  `paint_favicon`, `paint_radial_glow` (aurora), `paint_shield`, `paint_wind_emblem`,
  `primary_button`/`secondary_button`/`danger_button`, `format_count`/`format_bytes`,
  `lerp_color`, `fit_text`, `menu_item`.
- `crates/kuruf-ui/src/settings.rs` — `SettingsSection` (Privacidad, Filtros, Listas, Proxy,
  General, Acerca de), `SettingsState` (borrador + cachés + mensajes), `Feedback`,
  `parse_name_list`, `add_trusted_site`, `add_extra_subscription`, `remove_extra_subscription`,
  `clean_config_lists`, `read_cache`.
- `crates/kuruf-ui/src/update.rs` — `ListsUpdateState`: hilo + canal `mpsc`, `start(job)`,
  `poll()` no bloqueante, informe sintetizado si el hilo muere.
- `crates/kuruf-ui/src/ui/mod.rs` — `Action`, `render_app`, paneles, banner de avisos, helpers
  de layout (`centered_scroll`, `page_heading`, `icon_note`, `code_block`).
- `crates/kuruf-ui/src/ui/chrome.rs` — atajos (`Ctrl+T/W/L/R`), tira de pestañas con favicon
  local, toolbar con omnibox en píldora + badge del escudo + botones laterales, menú ☰, barra
  de estado.
- `crates/kuruf-ui/src/ui/newtab.rs` — nueva pestaña tipo Brave (aurora, buscador, tiles,
  estadísticas y «Acerca de Kürüf»).
- `crates/kuruf-ui/src/ui/preview.rs` — vista previa «Kürüf Shell · vista previa» con el plan
  real de `Shield::page_injection`, «Probar bloqueo», CSS/JS reales desplegables y nota honesta.
- `crates/kuruf-ui/src/ui/shield_panel.rs` — panel lateral del escudo.
- `crates/kuruf-ui/src/ui/settings_window.rs` — ventana de Ajustes (6 secciones).
- `crates/kuruf-ui/src/ui/history_window.rs`, `about_window.rs`, `bookmarks_window.rs`.
- `crates/kuruf-ui/tests/headless.rs` — tests de integración sin ventana.

## Modelo y API pública

```rust
pub struct KurufApp { /* … */ }
impl KurufApp {
    pub fn new(config_path: Option<PathBuf>) -> Result<Self, String>;
    pub fn from_config(config: Config, config_path: PathBuf) -> Result<Self, String>;
    pub fn ui(&mut self, ctx: &egui::Context);              // ctx.run_pass(input, |ctx| app.ui(ctx))
    pub fn render(&mut self, ui: &mut egui::Ui);            // raíz para eframe / host
    pub fn new_tab(&mut self, url: Option<&str>);
    pub fn close_tab(&mut self, index: usize);
    pub fn set_active_tab(&mut self, index: usize);
    pub fn navigate_active(&mut self, input: &str);
    pub fn navigate_active_to_url(&mut self, url: &str);
    pub fn reload_active(&mut self);
    pub fn go_back(&mut self) -> bool;
    pub fn go_forward(&mut self) -> bool;
    pub fn go_home(&mut self);
    pub fn open_settings(&mut self);
    pub fn open_settings_at(&mut self, section: SettingsSection);
    pub fn save_settings(&mut self);
    pub fn discard_settings(&mut self);
    pub fn toggle_shield_panel(&mut self);
    pub fn set_theme(&mut self, theme: &str);
    pub fn shield(&self) -> &Arc<Shield>;
    pub fn set_trusted_site(&mut self, site: &str, trusted: bool) -> Result<(), String>;
    pub fn apply_dynamic_rules(&mut self, text: &str) -> Result<DynamicRulesOutcome, String>;
    pub fn reload_shield(&mut self) -> Result<(), String>;
    pub fn run_block_tests_active(&mut self);
    pub fn start_lists_update(&mut self);
    pub fn start_lists_update_with<F: FnOnce() -> UpdateReport + Send + 'static>(&mut self, job: F);
    pub fn poll_lists_update(&mut self) -> bool;
    // + accesores: config, config_path, tabs, active_tab, history, settings(_mut),
    //   bookmarks_open, newtab_query(_mut), last_update_report, lists_reload_offered…
}
```

- `new(path)`: `Config::load` (o default) → `from_config`. `from_config`: valida y corrige la
  config en memoria (avisos como banner), construye catálogo (`Catalog::builtin().with_extra`),
  `Shield::from_config_with_internal` con las listas **activas ya cacheadas** en
  `config.lists_dir()`, carga el historial y deja una pestaña «Nueva pestaña». No escribe ni
  accede a la red.
- **Cero red implícita**: `new`, `from_config`, `ui`, `render`, `reload_shield`, navegación y
  ajustes solo leen config/caché disco y el escudo local. La única ruta con red es
  `start_lists_update`, que solo se invoca al pulsar «Actualizar listas ahora» (en
  `start_lists_update_with` se puede inyectar un trabajo falso para tests).

## Funcionalidad (base + rediseño tipo Brave)

### Rediseño visual (último requisito del usuario)

- **Paleta**: tema oscuro «noche» `#0b121a`, pizarra `#111c28`, superficie `#16273a`, acento
  celeste viento `#5cc8ff`, texto `#e6f1f7`, borde `#22384e`, omnibox `#0d1620`, pestaña activa
  elevada `#1a2735`. `kuruf-light` mantiene la misma estructura en claro limpio.
- **Barra de pestañas compacta** (32 px): favicon local generado por dominio (cuadrado de color
  determinista + inicial; emblema del viento para nueva pestaña; nunca favicons remotos), título
  truncado, activa con fondo elevado `#1a2735` y línea celeste sutil, cierre (×) animado al
  hover (siempre en la activa), «+» fijo a la derecha, scroll horizontal con muchas pestañas.
- **Toolbar**: atrás / adelante / recargar / inicio con hover circular animado; omnibox ancha en
  **píldora** (radio 20, fondo `#0d1620`, borde `#22384e`, foco celeste con halo suave animado
  vía `animate_bool_with_time`) con icono de estado a la izquierda (lupa / candado / escudo /
  aviso) y **badge del escudo dentro de la píldora a la derecha** (escudo + contador real de
  `Shield::stats().blocked_total`, color según estado del sitio, clicable → panel del escudo);
  a la derecha: marcadores, historial, listas, ajustes y menú ☰ (hover circular suave).
- **Nueva pestaña**: fondo degradado noche con **aurora procedural** (manchas de luz radiales
  con `Mesh` + rachas de viento celestes), emblema + «Kürüf» grande + lema, **buscador central
  en píldora** (Intro navega/busca con las mismas reglas que la omnibox), fila de **6 tiles
  grandes redondeados** con iconos locales (GitHub, DuckDuckGo, Privacidad, Listas, Historial,
  Ajustes; contenido sin red, hover elevado animado) y fila inferior con:
  - tarjeta **«Tu escudo en esta sesión»**: *Rastreadores y anuncios bloqueados* (valor real
    `blocked_total`), *Ancho de banda ahorrado (estimado)* (`blocked_total × 60 000 B`) y
    *Tiempo ahorrado (estimado)* (`blocked_total × 0,3 s`), con nota honesta «Estimación
    orientativa: 60 KB y 0,3 s por petición bloqueada.» y tooltip explicativo.
  - tarjeta sobria **«Acerca de Kürüf»**: estado del escudo («Escudo activo» / «Filtrado en
    pausa»), versión, listas activas y reglas cargadas, visitas en historial local y botón
    «Abrir panel del escudo».
  - Sin promos, VPN, tokens, monederos ni nada de BAT/crypto.
- **Panel del escudo**: cabecera con icono circular + «Escudo de Kürüf / Protección en tiempo
  real»; tarjeta de sitio actual (host, URL, badge de estado, interruptor «Sitio de confianza»
  animado); contadores de inyección en tarjetas 2×3; listas activas con reglas; botones
  «Recargar escudo» / «Actualizar listas…»; editor de reglas dinámicas + «Aplicar»; estadísticas
  del proceso en tarjetas (incluye ancho de banda estimado) + nota de modo proxy + reinicio.
- **Ajustes**: navegación lateral con 6 secciones (Privacidad, Filtros, Listas, Proxy, General,
  **Acerca de**), tarjetas, toggles animados y combos anchos (198 px). Ventana 820×566 (mínimo
  660×480) centrada; a 900×600 cabe entera. La sección «Acerca de» muestra emblema, versión,
  licencia, créditos y recordatorio de privacidad.
- **Fluidez**: `animate_bool_with_time` en hover de iconos, pestañas, tiles, switches, foco de
  la omnibox/buscador, botones y filas; radios consistentes (píldoras 20–23, tarjetas 12–16,
  iconos circulares); jerarquía tipográfica (46–56 marca, 21–26 títulos, 14 cuerpo, 11–12
  secundario).

### Resto de la funcionalidad (según brief original)

- **Omnibox**: `"example.com"` → `https://example.com/`; URL con esquema se conserva; texto con
  espacios o sin pinta de dominio → `https://duckduckgo.com/?q=…` (nunca Google; espacios
  colapsados y codificados con `+`); texto vacío no hace nada; títulos de pestaña derivados
  (`example.com`, `a.test/x`, `Búsqueda: …`).
- **Pestañas**: nueva (con o sin URL), cerrar cualquiera (si se cierra la última se crea una
  nueva), cambio de activa, pilas atrás/adelante por pestaña (incluida la página de nueva
  pestaña), recargar, inicio; `Ctrl+T`, `Ctrl+W`, `Ctrl+L` (enfoca la omnibox), `Ctrl+R`.
- **Vista previa**: tarjeta «Kürüf Shell · vista previa» con URL, host, estado de confianza,
  8 métricas reales de `shield.page_injection` (selectores, procedurales, scriptlets, HTML,
  bytes de CSS/JS, excepciones, reglas dinámicas), CSS/JS reales desplegables, nota honesta del
  render en Chromium (fase 2) y «Probar bloqueo» con 3 rastreadores conocidos contra
  `Shield::check` (bloqueado/permitido + filtro causante).
- **Sitio de confianza**: el toggle del panel añade/quita el host de
  `config.filters.trusted_sites` (al quitar elimina también entradas padre que lo cubrían),
  guarda la config en TOML, reconstruye el `Shield` y refresca las vistas previas.
- **Reglas dinámicas**: «Aplicar» valida primero con una `DynamicMatrix` aparte, actualiza la
  matriz del escudo (`set_dynamic_rules_text`), guarda en `config.filters.dynamic_rules` solo
  las líneas válidas (ignora vacías/`!`/`#`), informa de errores con nº de línea y refresca las
  vistas previas; si falla el guardado no se muta nada. Si se aplica desde el panel y luego se
  guardan Ajustes, estos conservan las reglas activas (no las pisan).
- **Ajustes**: borrador de `Config`; «Guardar cambios» limpia/valida (`Config::validate`,
  avisos visibles), guarda, reconstruye escudo/catálogo, refresca vistas previas y aplica tema;
  «Descartar»/X no guarda; si falla el guardado la ventana sigue abierta con el error.
  Privacidad (todos los campos, con editores de texto para `extra_params`/`allow_params`),
  Filtros (interruptor, sitios de confianza editables, enlace al panel para reglas dinámicas),
  Listas (catálogo con estado de caché/tamaño/edad, `enabled`, `auto_update`,
  `update_interval_hours` 1–720, suscripciones adicionales con validación de id/URL,
  `lists_dir()` visible y actualización en hilo), Proxy (`listen` con validación en vivo,
  inyección, `ca_dir`, comando de Chromium y ruta de la CA; sin lanzar procesos) y General
  (tema con miniaturas, locale, rutas locales).
- **Listas en hilo**: `std::thread` + `mpsc`; botón «Actualizar listas ahora» deshabilitado
  mientras descarga con spinner y repintado periódico (`request_repaint_after`); al terminar
  muestra actualizadas/fallidas/omitidas, refresca la caché mostrada y ofrece «Recargar
  escudo». Si no hay listas activas no lanza hilo ni red.
- **Historial**: ventana con título, URL, «hace X» (fecha en tooltip), clic para navegar en la
  pestaña activa, «Borrar historial»; `history.json` local (máx. 500, deduplicado por URL,
  escritura atómica tolerante a errores; archivo corrupto → historial vacío).
- **Marcadores**: ventana con 4 atajos estáticos locales (DuckDuckGo, Kürüf en GitHub, uBlock
  Origin, EasyList) que abren la vista previa en la pestaña activa; sin red.
- **Acerca de**: ventana con emblema, versión (`kuruf_engine::VERSION`), GPL-3.0-or-later,
  créditos (mapudungun, Chromium/ungoogled-chromium, listas, Rust/egui/eframe) y recordatorio
  sin telemetría; mismo contenido en Ajustes → Acerca de.
- **Temas**: `set_theme` cambia `config.general.theme` (en memoria, sin escribir) y `ui()`
  aplica los `Visuals`/estilos en cada frame (idempotente, también en contextos de test);
  `"system"` sigue al tema del sistema. `set_theme(desconocido)` → `kuruf-dark`.

## Tests (`cargo test -p kuruf-ui`)

- **Unitarios (23)**: omnibox (dominios, esquemas, búsqueda, codificación, hosts/sitios,
  títulos), historial (altas, tope 500, persistencia, corrupción, fechas/«hace X»), tema
  (paletas, `apply`, `clear_color`), widgets (formato, convexidad del escudo), ajustes
  (listas de nombres, sitios de confianza, suscripciones, limpieza), actualización en hilo
  (canal no bloqueante, panic del trabajo → informe de fallo), estimaciones de nueva pestaña.
- **Integración headless (24)** en `tests/headless.rs`:
  - dibujo de varios frames (incluido `RawInput::default()`), en 1280×800 y 900×600, con todas
    las ventanas/paneles abiertos; comprobación de que no se escribe nada sin pedirlo;
    - la nueva pestaña contiene la marca, el lema y «Escudo activo»;
  - omnibox (todas las reglas + estado), pestañas (nueva/cerrar/cambiar/títulos), atrás/adelante/
    recargar/inicio en vista previa;
  - sitio de confianza (persistencia, reconstrucción del escudo, refresco de vista previa,
    subdominios, quitar revierte, sitio inválido);
  - reglas dinámicas (aplicar, bloqueo real con `shield.check`, errores por línea, vaciado,
    persistencia); recarga del escudo releyendo listas cacheadas del disco;
  - «Probar bloqueo» (3 bloqueos reales con la lista interna; permitido en sitio de confianza);
  - temas (`set_theme` cambia `ctx.theme()`/`visuals`, valores raros sin pánico);
  - ajustes (borrador, guardar → archivo + escudo reconstruido + tema aplicado; descartar no
    guarda; validación de valores inválidos con avisos; error de guardado mantiene la ventana);
  - historial (registro, deduplicado, persistencia entre apps, borrado, corrupción tolerada);
  - actualización de listas (trabajo inyectado bloqueado en un canal: la UI no se bloquea,
    llega el informe, aviso, oferta de recargar; panic del hilo; sin listas activas no lanza
    nada);
  - atajos `Ctrl+T`, `Ctrl+L` (foco real en la omnibox vía `ctx.memory`), `Ctrl+W`;
  - `new()` con TOML, TOML corrupto → `Err`, ruta vacía → `Err`;
  - **layout**: todas las pantallas/estados (nueva pestaña, vista previa, panel, 6 secciones de
    Ajustes, historial, acerca de, marcadores, menú) a 900×600 y 1280×800 sin que ninguna forma
    visible se salga de la ventana; métricas de la vista previa en filas completas (4 y 2
    columnas); la nueva pestaña muestra el contador real de bloqueos y las estimaciones
    (p. ej. 3 bloqueos → «175,8 KB», «0,9 s») y no contiene «VPN», «Rewards», «token»,
    «cripto», «wallet» ni «Brave».
- **Doctest (1)**: ejemplo de uso sin ventana con `run_pass`.

## Integración en el fork de Chromium (fase 2)

- `TabContent` (`tabs.rs`) tiene hoy `NewTab` y `Preview(PreviewState)`; está documentado que la
  fase 2 añade `WebContents(/* handle */)` y que la zona central de `KurufApp::render`
  (CentralPanel de `ui/mod.rs`) es donde se aloja la superficie nativa de Chromium en lugar de
  la vista previa. El resto (pestañas, omnibox, badge/panel del escudo, ajustes, historial,
  marcadores) ya está separado de la vista y no cambia.
- El host del fork puede usar `KurufApp::render(ui)` con su propio `Ui` raíz o `ui(ctx)` desde
  un pase de egui; `shield()` expone el `Arc<Shield>` compartido con el motor/proxy, y
  `set_trusted_site`/`apply_dynamic_rules`/`reload_shield` permiten sincronizar cambios.
- La navegación del fork puede llamar `navigate_active_to_url`/`new_tab(Some(url))`; las pilas
  `back`/`forward` de `Tab` ya son independientes del contenido.

## Limitaciones conocidas

- **Render web real**: en standalone las páginas se muestran como vista previa con el plan del
  escudo; no se descarga ni pinta HTML remoto (por diseño; llegará con el `WebContents` del
  fork).
- **Marcadores**: son 4 atajos estáticos locales; no hay edición/importación de marcadores del
  usuario (no formaba parte del contrato).
- **Estimaciones**: ancho de banda (60 KB) y tiempo (0,3 s por bloqueo) son orientativos y así
  se etiqueta; el bloqueo mostrado es el contador real del proceso (`blocked_total`).
- **Actualización automática de listas**: `auto_update`/`update_interval_hours` se guardan en la
  config para el núcleo/proxy; la UI nunca descarga sola (solo el botón explícito).
- **Comentarios en reglas dinámicas**: el editor los muestra, pero en `config.filters.dynamic_rules`
  solo se guardan las líneas de reglas válidas (los comentarios se pierden al recargar el
  escudo/editar desde la config).
- **Pestañas**: no hay arrastrar-y-soltar para reordenar ni previsualización de pestaña; el
  scroll sigue a la pestaña activa. Los controles de ventana son los nativos del sistema.
- **Tema `system`**: sigue `ctx.system_theme()` (en headless sin tema del sistema cae en oscuro).
- **Accesibilidad/IO**: no se añadió `accesskit` (no era necesario para el alcance); la ventana
  se verificó visualmente en Windows a 150 % de escalado; el escalado de egui es el nativo.
- **Tamaño de ventana**: con 1280×800 el contenido cabe con holgura; en 900×600 la nueva
  pestaña y la vista previa usan scroll si hace falta y el resto de ventanas caben enteras
  (comprobado por el test de layout).
