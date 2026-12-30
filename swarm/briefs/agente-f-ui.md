# Agente F — `kuruf-ui` (interfaz de navegador en Rust con egui)

Eres el dueño de la UI de Kürüf: una interfaz de navegador completa escrita en Rust
con egui/eframe. En el Kürüf completo (fork de Chromium), esta UI sustituye al chrome
de Chromium y se conecta al motor; en modo standalone/preview de esta fase se ejecuta
como app de escritorio y usa el `Shield` real (motor + listas + config) para mostrar el
panel del escudo, ajustes, listas, historial y pestañas. Lee `swarm/README.md`,
`docs/CONTRACTS.md` (secciones 3, 5 y 6) y el código real de `kuruf-config`,
`kuruf-engine`, `kuruf-lists` (ya compilan y tienen tests).

## Archivos que posees

- `crates/kuruf-ui/**` (Cargo.toml, src/lib.rs, src/main.rs, módulos, tests)
- `swarm/reports/agente-f-ui.md`

No toques otros crates ni archivos del repo. No hagas commits.

## Entorno

Windows + PowerShell 5.1. Antes de cargo: `$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Users\Isban\scoop\apps\mingw-winlibs\current\bin;$env:Path"`.
No uses `&&` (usa `;`). Rust 1.101.0 `x86_64-pc-windows-gnu`. Red disponible. `gcc`
funciona. Averigua la última versión de `eframe`/`egui` en crates.io (`cargo search eframe`)
y elige features que compilen en Windows GNU sin C extra: p. ej.
`eframe = { version = "...", default-features = false, features = ["glow", "default_fonts", "x11", "wayland"] }`
(las features x11/wayland solo aplican en Linux; en Windows no estorban) — si
`default-features = false` da problemas, usa `eframe = "..."` y comprueba. La compilación
de eframe/egui puede tardar varios minutos la primera vez; ten paciencia y no relances
compilaciones en bucle.

## Objetivo

Una app de escritorio `kuruf-ui` (bin) + librería `kuruf_ui` testeable sin ventana.
Debe verse y sentirse como un navegador moderno, oscuro, limpio y rapidísimo, con
identidad Kürüf (nombre mapuche: *kürüf* = viento; lema «El viento no deja rastro»),
todo en español, sin ninguna petición de red al arrancar (privacidad: no favicons
remotos, no fuentes descargadas, no telemetría; solo lectura de config/listas cacheadas
locales).

### Modelo y estado (en `lib.rs` o módulos)

```rust
pub struct KurufApp { /* estado */ }

impl KurufApp {
    /// Carga config desde `config_path` (o default), construye catálogo + Shield con las
    /// listas cacheadas en config.lists_dir() (vía Shield::from_config_with_internal).
    /// NO accede a la red. Deja una pestaña "Nueva pestaña" abierta.
    pub fn new(config_path: Option<PathBuf>) -> Result<Self, String>;
    /// Constructor para tests: config ya cargada y ruta donde guardar.
    pub fn from_config(config: Config, config_path: PathBuf) -> Result<Self, String>;
    /// Dibuja toda la UI (pestañas, barra, contenido, paneles, ventanas). Testeable con
    /// egui::Context::default().run(...) sin ventana.
    pub fn ui(&mut self, ctx: &egui::Context);
    // Métodos públicos útiles para tests y para el host del fork:
    pub fn new_tab(&mut self, url: Option<&str>);
    pub fn close_tab(&mut self, index: usize);
    pub fn navigate_active(&mut self, input: &str); // omnibox: URL o búsqueda
    pub fn reload_active(&mut self);
    pub fn open_settings(&mut self);
    pub fn toggle_shield_panel(&mut self);
    pub fn set_theme(&mut self, theme: &str); // aplica Visuals Kurüf
    pub fn shield(&self) -> &Arc<Shield>;
    // ...
}
```
Puedes añadir lo que necesites; los tests deben poder manejar el estado sin ventana.

### Funcionalidad (todo en español)

1. **Pestañas** (`Tab { id, title, url, input, preview/page state, back/forward stacks }`):
   - Tira de pestañas elegante: pestaña activa resaltada, botón cerrar (x) en cada una,
     botón "+" para nueva pestaña, truncado de títulos largos, muchas pestañas con scroll.
   - `Ctrl+T` nueva pestaña, `Ctrl+W` cerrar activa, `Ctrl+L` enfocar omnibox.
2. **Barra de herramientas + omnibox**:
   - Botones atrás/adelante (con historial por pestaña en preview), recargar, inicio.
   - Omnibox con icono de candado/escudo según `https://` / sitio de confianza, texto
     editable, Enter navega; si el texto no parece URL (sin esquema y sin punto, o con
     espacios) busca en **DuckDuckGo** (`https://duckduckgo.com/?q=...`, nunca Google).
     Normaliza: si parece dominio y no trae esquema → `https://`.
   - Botón del escudo con badge (muestra si el sitio actual es de confianza) que abre el
     panel del escudo. Menú (☰) con Ajustes, Historial, Listas, Acerca de.
3. **Contenido de la pestaña**:
   - Nueva pestaña: página de inicio Kürüf con la marca, lema, estado del escudo
     (reglas cargadas, listas activas, versión) y tarjetas/atajos estáticos (nada de
     red). Diseño cuidado (tipografía grande, acentos celestes/viento).
   - Página de vista previa (cuando se navega en modo standalone): muestra una tarjeta
     "Kürüf Shell · vista previa" con la URL, estado de confianza del sitio, y lo que
     el escudo inyectaría (`shield.page_injection(url)`: nº de selectores cosméticos,
     procedurales, scriptlets, bytes de CSS/JS) + una nota honesta de que el render de
     páginas web lo hace el núcleo Chromium del fork (fase de integración). Añade un
     botón "Probar bloqueo" que evalúe 3 URLs de trackers conocidos contra
     `shield.check(...)` y muestre el resultado (bloqueado/permitido con el filtro).
     No simules navegar por Internet de verdad.
   - En el fork (fase 2) esta zona alojará el `WebContents` de Chromium; deja el diseño
     preparado (por ejemplo, `enum TabContent`/trait) y documéntalo.
4. **Panel del escudo** (lateral derecho o ventana, alternable):
   - Sitio actual: host, estado (protegido / de confianza), interruptor "Sitio de
     confianza" que añade/quita el host de `config.filters.trusted_sites`, guarda la
     config y reconstruye el `Shield`.
   - Contadores de inyección para la página actual (obtenidos de `page_injection`),
     listas activas con nº de reglas (de `shield.engine_stats()`), botón "Recargar
     escudo" (relee listas cacheadas y reconstruye `Shield`).
   - Reglas dinámicas activas (de `shield.dynamic_rules()`), con editor de texto
     ("My rules": una por línea) y botón Aplicar que llame a
     `shield.set_dynamic_rules_text(...)`, actualice `config.filters.dynamic_rules` y
     guarde.
   - Estadísticas del proceso (`shield.stats()`): peticiones, bloqueadas, etc. (en
     standalone estarán a cero salvo las pruebas; muestra nota de que en modo proxy las
     cifras las lleva el proceso que enruta el tráfico).
5. **Ajustes** (ventana egui con secciones o pestañas laterales; edita un borrador
   `Config` y se aplica con "Guardar cambios" → `config.save(&config_path)` + reconstruir
   `Shield` + aplicar tema; "Descartar" cierra sin guardar):
   - **Privacidad**: `enabled`, `strip_tracking_params`, `send_gpc`, `send_dnt`,
     `referrer_policy` (combo: off / cross-origin-strict / same-origin / strip-all),
     `client_hints` (combo: allow / minimize / disable), `https_upgrade`,
     `strip_tracking_headers`, `hardening_js`, `disable_webrtc`, `extra_params` y
     `allow_params` (editores de texto separados por comas o líneas).
   - **Filtros**: `enabled`, `trusted_sites` (lista editable: añadir/quitar),
     `dynamic_rules` (ya en panel; puedes duplicar o enlazar).
   - **Listas**: catálogo (id, título, descripción, activa con checkbox que edita
     `config.lists.enabled`, `default_enabled`, estado en caché con tamaño y edad).
     Botón "Actualizar listas ahora" que lanza en un hilo (`std::thread`) +
     `std::sync::mpsc` una actualización real con `kuruf_lists::update_lists` para las
     activas usando `Fetcher`, sin bloquear la UI; al terminar muestra resultado
     (actualizadas/fallidas) y ofrece recargar el escudo. `extra_subscriptions`:
     añadir (id, título, URL) / quitar. `auto_update`, `update_interval_hours`.
     `config.lists_dir()` visible.
   - **Proxy**: `listen`, `inject_cosmetics`, `inject_scriptlets`, `ca_dir` (opcional).
     Muestra texto de ayuda con el comando de Chromium para usar el proxy y dónde está
     el CA (sin lanzar procesos).
   - **General**: `theme` (kuruf-dark / kuruf-light / system), `locale`.
   - Nada de crashes con valores inválidos (usa `Config::validate`, muestra avisos).
6. **Historial**: ventana/panel con entradas (título, URL, hace X), clic para navegar en
   la pestaña activa, botón "Borrar historial". Persistencia local en
   `<data_dir>/history.json` (máx. 500 entradas; escritura tolerante a errores; nunca
   sale a la red).
7. **Acerca de**: marca, versión (`kuruf_engine::VERSION`), licencia GPL-3.0-or-later,
   créditos breves (Kürüf = viento en mapudungun; Chromium + ungoogled-chromium + Rust),
   y recordatorio de que no hay telemetría.
8. **Estética**: tema oscuro "kuruf-dark" (fondos azul-pizarra muy oscuro, acento celeste
   viento ~#5cc8ff, texto claro, bordes redondeados suaves, tipografía jerárquica) y
   "kuruf-light" (claro limpio). Aplica `egui::Visuals` personalizados en `ui()`/`set_theme`
   (no hace falta fuente externa; default fonts de egui incluyen acentos y ü). Cuidado
   con el layout: que no se solapen elementos en ventanas 1280×800 y 900×600 (usa
   `TopBottomPanel`, `CentralPanel`, `SidePanel`, `ScrollArea`, `Grid`).
9. **Binario** `kuruf-ui` (`src/main.rs`): `eframe::run_native` con título "Kürüf",
   tamaño inicial 1280×800, tamaño mínimo ~900×600, icono opcional (puedes generar uno
   simple proceduralmente o prescindir), soporta `--config PATH` (lee `std::env::args`).
   No debe abrir ninguna conexión de red.
10. **Sin telemetría ni red**: ni en `new` ni en `ui`; la única red ocurre si el usuario
    pulsa "Actualizar listas" (explícito).

## Tests (offline, sin ventana, `cargo test -p kuruf-ui`)

- Construir `KurufApp::from_config` con `storage.data_dir` en un directorio temporal
  (crea config con `Config::default()` y `lists_dir` vacío) y dibujar varios frames con
  `egui::Context::default().run(egui::RawInput::default(), |ctx| app.ui(ctx))` sin pánicos.
- Navegación omnibox: `"example.com"` → `https://example.com/`; `"https://a.test/x"` se
  mantiene; `"hola mundo"` → búsqueda DuckDuckGo con `%20`/`+`; espacios recortados;
  texto vacío no hace nada.
- Pestañas: nueva, cerrar (incluida la activa; si se cierra la última se crea una nueva),
  cambio de activa; el título se actualiza al navegar; atrás/adelante en preview.
- Escudo: toggle de sitio de confianza modifica `config.filters.trusted_sites`, guarda
  archivo, reconstruye shield y `shield.is_trusted(url)` es true; quitar lo revierte.
- `set_theme("kuruf-light")` / `"kuruf-dark"` no entra en pánico y cambia visuals.
- Ajustes: abrir, modificar borrador, guardar → archivo de config actualizado y shield
  reconstruido; descartar no guarda.
- Reglas dinámicas: aplicar `"ads.example * * block"` → `shield.dynamic_rules()` contiene
  1 regla y `shield.check` bloquea `https://ads.example/x.js`.
- Historial: navegar dos URLs y ver entradas; borrar; persistencia (crear nueva app con
  mismo config/data dir y comprobar que se cargó el historial).
- Actualización de listas: no probar red; al menos el estado "descargando" y manejo de
  canal sin bloquear (puedes inyectar un closure/mecanismo de actualización falso si
  separas la lógica; opcional).

## Flujo de trabajo

1. Crea `crates/kuruf-ui/Cargo.toml` con eframe/egui + deps path (`kuruf-config`,
   `kuruf-engine`, `kuruf-lists`, `serde`, `serde_json`). Comprueba que `eframe` compila
   (cargo check) antes de escribir toda la UI; si la versión más reciente falla, prueba
   una anterior estable.
2. Modelo/estado + lógica (tests) → UI por secciones (tema, pestañas, toolbar, new tab,
   preview, escudo, ajustes, historial, acerca de) → binario → pulido visual.
3. `cargo test -p kuruf-ui` y `cargo build -p kuruf-ui` en verde.
4. Escribe `swarm/reports/agente-f-ui.md` (versión de eframe/egui, arquitectura, cómo
   se integra en el fork, tests, limitaciones) y responde con un resumen breve.

Prioriza que compile, que los tests pasen y que la UI se vea bien y sea usable. Si
eframe diera un problema insalvable en este entorno (no debería), informa con detalle
en el reporte y entrega al menos la lógica + tests con un backend mínimo.
