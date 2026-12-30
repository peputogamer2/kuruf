# Kürüf — Contratos entre crates (v0.1)

Este documento fija las APIs públicas y la semántica que los agentes del swarm deben
respetar para que los crates encajen sin retrabajo. Si algo no está aquí, el agente
dueño del crate decide y lo documenta en el rustdoc de su crate.

Reglas generales:

- **No cambiar los nombres/firmas de este contrato** sin avisar en el reporte final.
  Se pueden **añadir** métodos, tipos y campos con `#[serde(default)]` si hace falta.
- Rust estable ≥ 1.80, edición 2021. `unsafe` prohibido salvo en `kuruf-ffi`.
- Código e identificadores en inglés; textos de cara al usuario y docs en español.
- Cabecera `// SPDX-License-Identifier: GPL-3.0-or-later` en cada archivo fuente.
- Nada de pánicos con datos no confiables (filtros, URLs, HTML, respuestas de red):
  parsear con `Result`/`Option`, nunca `unwrap()`/`expect()` sobre entrada externa.
- Tests **offline** y rápidos. Los tests de red usan servidores locales (`TcpListener`).
- Solo se editan los archivos del propio crate (y `swarm/reports/<agente>.md`).
  No tocar `Cargo.toml` de la raíz, `Cargo.lock` a mano, ni crates de otros agentes.
  Se pueden añadir dependencias de crates.io en el `Cargo.toml` propio (versiones
  explícitas; confirmar que compilan en este Windows `x86_64-pc-windows-gnu`).
- Toolchain: `C:\Users\Isban\.cargo\bin` no está en el PATH; en cada shell PowerShell:
  `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
  PowerShell 5.1: no usar `&&`; usar `;` o `if ($LASTEXITCODE -eq 0) { ... }`.
  Para compilar crates con C (p. ej. `ring` vía `ureq`) se instaló mingw-w64
  (WinLibs) con scoop; `gcc` debe estar en el PATH del sistema. Si `gcc` no aparece,
  prepender `C:\Users\Isban\scoop\shims`.

---

## 1. `kuruf-resources` (agente A)

Biblioteca de scriptlets (JS propio, compatible con llamadas `+js(...)` de uBO) y
recursos neutered para `$redirect=`.

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind { Scriptlet, Redirect }

#[derive(Clone, Copy, Debug)]
pub struct ScriptletDef {
    pub name: &'static str,                 // canónico, sin ".js": "set-constant"
    pub aliases: &'static [&'static str],   // "set.js", "set", "set-constant.js", ...
    pub description: &'static str,
}

pub fn scriptlets() -> &'static [ScriptletDef];
pub fn has_scriptlet(name: &str) -> bool;
/// Resuelve nombre o alias (con o sin ".js") al nombre canónico.
pub fn canonical_scriptlet(name: &str) -> Option<&'static str>;
/// Devuelve JS autocontenido (IIFE + try/catch) que ejecuta el scriptlet con `args`
/// en el contexto de página. `None` si el scriptlet no existe.
pub fn scriptlet_js(name: &str, args: &[String]) -> Option<String>;

#[derive(Clone, Copy, Debug)]
pub struct RedirectResource {
    pub name: &'static str,
    pub mime: &'static str,
    pub body: &'static [u8],
    pub aliases: &'static [&'static str],
}

pub fn redirects() -> &'static [RedirectResource];
/// Resuelve el token de `$redirect=` / `$redirect-rule=` / `$empty`.
/// Acepta alias exactos y nombres desconocidos con extensión conocida
/// (.js, .css, .gif, .png, .html, .htm, .json, .xml, .txt, .svg) devolviendo el
/// noop del tipo correcto. Desconocido sin extensión -> None.
pub fn redirect(name: &str) -> Option<&'static RedirectResource>;
```

Scriptlets mínimos (nombres canónicos; alias entre paréntesis):
`abort-on-property-read` (aopr, aopr.js), `abort-on-property-write` (aopw, aopw.js),
`abort-current-script` (acis, acis.js), `set-constant` (set, set.js),
`prevent-setTimeout` (no-setTimeout-if, nostif, setTimeout-defuser.js),
`prevent-setInterval` (no-setInterval-if, nosiif, setInterval-defuser.js),
`prevent-fetch` (prevent-fetch.js), `prevent-xhr` (prevent-xhr.js),
`json-prune` (json-prune.js), `remove-cookie` (cookie-remover.js),
`set-cookie` (set-cookie.js), `noeval` (noeval.js, silent-noeval.js),
`nowebrtc` (nowebrtc.js), `prevent-addEventListener` (prevent-addEventListener.js),
`remove-node-text` (rmnt, rmnt.js, remove-node-text.js),
`disable-newtab-links` (sin args), `prevent-window-open` (nowoif.js, window.open-defuser.js).

Semántica JS: implementación propia (no copiar código de uBO), robusta (try/catch,
no romper la página, `Object.defineProperty` con getter/setter que lanza
`ReferenceError` para abortar, valores `true/false/null/undefined/emptyArr/emptyObj/
noopFunc/noopPromise` en `set-constant`, regex o subcadena en `needle`, etc.).
Verificar el JS generado con `node --check` durante el desarrollo (Node está instalado).

Recursos neutered: `noopjs` (JS vacío), `noop.txt`, `noop.html`, `noop.css`,
`noop.json`, `noop.xml`, `noop.gif` (GIF 1x1 transparente real), `noop.png` (PNG 1x1
válido), `noop.svg`, `noop-vast2.xml` (VAST mínimo válido), `noop-vmap1.0.xml` (VMAP
mínimo válido). Alias habituales de uBO mapeados a estos: p. ej.
`google-analytics_analytics.js` → noopjs, `googletagservices_gpt.js` → noopjs,
`googletagmanager_gtm.js` → noopjs, `amazon-adsystem.com/aax2/amzn_ads.js` → noopjs,
`noopframe` → noop.html, `nooptext` → noop.txt, `empty` → noop.txt, `noop-1s.mp4` → None
(no hay vídeo). Tests: catálogo no vacío, alias, bytes de imágenes válidos (firma
GIF89a/PNG), `redirect("foo.js")` → JS.

---

## 2. `kuruf-adblock` (agente A)

Depende de `kuruf-resources`, `regex`, `url`, `psl`, `serde` (derive) y lo que haga falta.
El motor debe ser `Send + Sync` una vez cargado y quedar **inmutable** para consultas
concurrentes (la matriz dinámica usa `RwLock` o equivalente internamente).

### 2.1 Tipos públicos

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestType {
    Document, Subdocument, Stylesheet, Script, Image, Font, Media,
    Xhr, Websocket, Ping, Other,
}
impl RequestType {
    pub fn from_name(name: &str) -> RequestType; // "document","subdocument"|"frame","stylesheet"|"css","script","image","font","media","xhr","xmlhttprequest","websocket","ping"|"beacon","other"; desconocido -> Other; case-insensitive
    pub fn from_mime(mime: &str) -> RequestType; // content-type -> tipo (html->Document, css->Stylesheet, js->Script, image/*->Image, font/*->Font, audio|video->Media, json|xml|text/plain->Xhr, otro->Other)
    pub fn as_str(&self) -> &'static str;
}

pub struct Request<'a> {
    pub url: &'a str,
    pub document_url: Option<&'a str>, // URL de la página/origen que inicia la petición
    pub request_type: RequestType,
    pub method: &'a str,               // "GET" por defecto
}
impl<'a> Request<'a> {
    pub fn new(url: &'a str, document_url: Option<&'a str>, request_type: RequestType) -> Self; // method "GET"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MatchKind { Block, Allow, Redirect, Csp, RemoveParam, DynamicBlock, DynamicAllow }

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MatchedFilter {
    pub list_id: String,
    pub text: String,       // texto original del filtro (o "from to type action" para dinámicos)
    pub kind: MatchKind,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RemoveParam {
    pub pattern: Option<String>, // None = todos los parámetros; Some("utm_source") o Some("^utm_") si is_regex
    pub is_regex: bool,
    pub except: bool,            // regla @@...$removeparam (excepción)
    pub raw: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NetworkDecision {
    pub blocked: bool,
    pub redirect: Option<String>,   // token de recurso ($redirect / $redirect-rule / $empty)
    pub csp: Vec<String>,           // valores CSP a aplicar a la respuesta del documento
    pub remove_params: Vec<RemoveParam>,
    pub matched: Vec<MatchedFilter>,
    pub allowed: bool,              // una excepción/allow anuló un bloqueo
    pub trusted_site: bool,         // @@...$document
    pub generichide: bool, pub specifichide: bool, pub elemhide: bool, // de @@...$ghide/$shide/$ehide
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScriptletCall {
    pub name: String,        // tal como se escribió, sin ".js" final si venía con él
    pub args: Vec<String>,   // argumentos ya desempaquetados/desescapados
    pub raw: String,         // contenido completo dentro de +js(...)
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HtmlFilter { pub selector: String, pub raw: String, pub specific: bool }

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CosmeticCounts { pub hide: usize, pub procedural: usize, pub scriptlets: usize, pub html: usize, pub exceptions_applied: usize }

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CosmeticResult {
    pub hide_selectors: Vec<String>,       // selectores CSS planos a ocultar
    pub css: String,                       // CSS listo: `sel, sel2 { display: none !important; }` (vacío si no hay)
    pub procedural_selectors: Vec<String>, // selectores con operadores procedurales
    pub js: String,                        // runtime procedural (si hay) + scriptlets resueltos (vía kuruf-resources)
    pub scriptlets: Vec<ScriptletCall>,    // solo los que tienen implementación en kuruf-resources
    pub unknown_scriptlets: Vec<ScriptletCall>,
    pub html_filters: Vec<HtmlFilter>,
    pub elemhide: bool, pub generichide: bool, pub specifichide: bool, // desactivado por excepciones
    pub counts: CosmeticCounts,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ListStats {
    pub list_id: String, pub lines: usize, pub network: usize, pub exceptions: usize,
    pub cosmetic: usize, pub cosmetic_exceptions: usize, pub scriptlets: usize,
    pub html_filters: usize, pub badfilters: usize, pub unsupported: usize, pub errors: usize,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EngineStats {
    pub lists: Vec<ListStats>, pub network_filters: usize, pub cosmetic_filters: usize,
    pub scriptlet_filters: usize, pub html_filters: usize, pub dynamic_rules: usize,
}
```

### 2.2 Motor

```rust
pub struct FilterEngine { /* ... */ } // Send + Sync
impl FilterEngine {
    pub fn new() -> Self;
    pub fn add_filter_list(&mut self, list_id: &str, text: &str) -> ListStats; // reemplaza la lista si ya existía
    pub fn remove_filter_list(&mut self, list_id: &str) -> bool;
    pub fn list_ids(&self) -> Vec<String>;
    pub fn finalize(&mut self); // reconstruye índices; idempotente. check_* debe funcionar sin llamarlo (add/remove ya dejan el motor consultable)
    pub fn check_network(&self, req: &Request<'_>) -> NetworkDecision;
    pub fn cosmetic_for(&self, document_url: &str) -> CosmeticResult;
    pub fn stats(&self) -> EngineStats;

    // Matriz dinámica (interior mutable; &self para compartir entre hilos)
    pub fn set_dynamic_rule(&self, rule: DynamicRule) -> Option<DynamicAction>; // acción previa en la misma celda
    pub fn remove_dynamic_rule(&self, rule: &DynamicRule) -> Option<DynamicAction>;
    pub fn dynamic_rules(&self) -> Vec<DynamicRule>;
    pub fn dynamic_matrix(&self) -> DynamicMatrix;
    /// Reemplaza TODAS las reglas por las de `text` (formato "My rules"). Devuelve un resultado por línea no vacía/no comentario.
    pub fn set_dynamic_rules_text(&self, text: &str) -> Vec<Result<DynamicRule, String>>;
}
```

### 2.3 Filtros de red — sintaxis y semántica

- Líneas en blanco, `!...` y `#...` (solo si no es cosmética: `##`, `#@#`, `#?#`, `#$#`,
  `#%#`) se ignoran. Cabeceras `[Adblock Plus 2.0]` ignoradas. Quitar `\r`.
- Detección de cosmética **antes** que red: `##`, `#@#`, `#?#` (procedural), `##^`
  (HTML), `#$#`/`#%#` (no soportadas → `unsupported`).
- Red: prefijo `@@` = excepción. Opciones tras el último `$` (si el patrón empieza por
  `/`, las opciones empiezan en el primer `$` posterior al `/` de cierre; un regex
  `/a$b/` sin opciones no se parte).
- Patrón: `||dominio^` (ancla a dominio: coincide con el dominio y subdominios),
  `|` al inicio/fin (ancla), `*` comodín, `^` separador (cualquier carácter que no sea
  letra, dígito, `_`, `-`, `.`, `%`, o fin de URL), `/regex/` (regex con `regex` crate,
  case-insensitive salvo `$match-case`; regex inválido → `errors`/`unsupported`, sin pánico),
  y si no, subcadena literal. Los filtros de patrón vacío no aplican.
- Opciones de tipo: `script`, `image`, `stylesheet`/`css`, `object`, `xmlhttprequest`/`xhr`,
  `subdocument`/`frame`, `document`/`doc`, `media`, `font`, `other`, `websocket`,
  `ping`/`beacon`, `all`. Sin opción de tipo = todos los tipos.
  Mapeo a `RequestType`: `object` → Other; `xmlhttprequest` → Xhr; `ping` → Ping;
  `subdocument` → Subdocument; `document` → Document.
- `third-party`/`3p`, `first-party`/`1p`: se compara el dominio registrable (eTLD+1 vía
  `psl`, fallback por etiquetas para IP/localhost) de `url` y `document_url`. Sin
  `document_url` → first-party. Ojo: dominios distintos con mismo eTLD+1 son first-party.
- `domain=a.com|~b.com` (alias `from=`): dominio del documento origen (`document_url`;
  si no hay, no coincide). `ejemplo.com` coincide con el dominio y subdominios; `~`
  excluye; `*` = cualquiera. Semántica: al menos un positivo coincidente (o solo
  negativos = todos menos esos) y ningún negativo coincidente.
- `denyallow=a.com|b.com`: si el host de la petición coincide con alguno, el filtro no
  aplica (solo tiene sentido junto a `$domain=`).
- `important`, `match-case`, `badfilter` (desactiva el filtro idéntico sin `badfilter`;
  procesar tras cargar todas las listas), `redirect=token`, `redirect-rule=token`,
  `empty` (equivale a `redirect=noop.txt`), `csp=valor`, `removeparam[=valor]`,
  `generichide`/`ghide`, `specifichide`/`shide`, `elemhide`/`ehide`, `genericblock`.
- Opciones desconocidas o no soportadas (`$cookie`, `$header`, `$permissions`, `$popup`,
  `$method=`, `$to=`, `$inline-script`, `$uritransform`, `$replace`, `$removeheader`, ...)
  → filtro no soportado (`unsupported += 1`), nunca error fatal.
- `$redirect` / `$redirect-rule` (semántica uBO): un filtro con `$redirect=token` que
  aplica BLOQUEA la petición y pide sustituirla por el recurso `token`
  (`blocked=true`, `redirect=Some(token)`). Un filtro con `$redirect-rule=token` NO
  bloquea por sí mismo: solo aporta el recurso de redirección cuando la petición ya
  queda bloqueada por otro filtro; si nada más la bloquea, la petición se permite. Si
  hay bloqueo y coinciden varios, gana el token de un filtro `$redirect`; si no, el de
  un `redirect-rule`. Una excepción `@@` que anule el bloqueo también anula la
  redirección. El token no se resuelve aquí (lo resuelve `kuruf-resources::redirect`).
- `$csp=valor`: aplica a peticiones `Document`/`Subdocument`; se acumulan en `csp`.
  Excepción `@@...$csp=valor` elimina ese valor; excepción `@@...$csp` (sin valor)
  elimina todos. `$csp` sin valor en filtro normal → no soportado.
- `$removeparam=valor`: se acumulan en `remove_params` (regla normal `except=false`).
  `@@...$removeparam=valor` → `except=true`. `$removeparam` sin valor → `pattern: None`
  (todos). Valor `/regex/` → `is_regex=true` (sin las barras). Valor `~foo` → no
  soportado. Helpers públicos en el crate:
  ```rust
  pub fn apply_remove_params(url: &str, rules: &[RemoveParam]) -> String;
  // Aplica reglas except=false (en orden) salvo que una regla except=true coincida
  // con el parámetro (mismo pattern o regex). Emparejamiento por nombre de parámetro
  // (decodificado, case-insensitive para literales). Conserva orden/duplicados del
  // resto, fragmento y URL si no hay cambios. Si pattern=None (sin excepciones que
  // coincidan) quita todos los parámetros.
  pub fn regex_is_valid(pattern: &str) -> bool; // opcional
  ```
- Excepciones `@@`:
  - `$document` → `trusted_site = true`, `blocked = false`, sin redirect/csp/removeparam
    (sitio de confianza: el integrador además desactiva cosmética/scriptlets).
  - `$elemhide`, `$generichide`, `$specifichide`, `$genericblock` → flags en la decisión;
    `$genericblock` desactiva los filtros de bloqueo **genéricos** (sin `$domain=`) para
    esa petición.
  - `$csp` y `$removeparam` según arriba.
  - Excepción normal: anula bloqueos normales que coincidan (marca `allowed=true` y
    `blocked=false`, deja `matched` con Allow y el Block). No anula reglas `$important`
    (salvo excepción también `$important`). Un bloqueo `$important` gana a excepciones
    no importantes; una excepción `$important` gana a todo.
  - `@@||sitio^$document` suele ser específico del documento; evaluar con `document_url`
    si existe, si no con `url`.
- Precedencia final: si `trusted_site` → permitido. Reunir bloqueos (Block/Redirect) y
  excepciones (Allow) aplicables; aplicar reglas de `important`. Si queda bloqueo →
  `blocked=true` (con `redirect` si la regla ganadora lo trae). Si no → `blocked=false`.
  `matched` contiene todo lo relevante (bloqueos, excepciones, csp, removeparam y
  reglas dinámicas) para el panel del escudo.
- Matriz dinámica (tipos en el crate):
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
  #[serde(rename_all = "kebab-case")]
  pub enum DynamicType { Image, Media, Stylesheet, Script, Xhr, Frame, Other, All }
  impl DynamicType { pub fn from_request_type(t: RequestType) -> DynamicType; pub fn as_str(&self) -> &'static str; } // Document|Subdocument->Frame, Font|Websocket|Other->Other, Ping->Xhr, All sólo como regla
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
  #[serde(rename_all = "kebab-case")]
  pub enum DynamicAction { Allow, Block, Noop }
  #[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
  pub struct DynamicRule { pub from: Option<String>, pub to: Option<String>, pub kind: DynamicType, pub action: DynamicAction }
  ```
  - Texto ("My rules" de uBO): 4 tokens `[from=]<src> [to=]<dest> <type> <action>`, con
    `*` para comodín. `src`/`dest` pueden llevar prefijo `from=`/`to=`. Comentarios
    `!`/`#` y líneas vacías se ignoran (`parse` devuelve `Vec<Result<...>>` solo de
    líneas con contenido). Tipos: `*`, `image`, `media`, `stylesheet`, `script`, `xhr`,
    `frame`, `other`. Acciones: `allow`, `block`, `noop` (case-insensitive).
    `Display` produce `from to type action` (`*` cuando `None`).
  - `from`/`to` = `Some("example.com")` coincide con ese dominio y sus subdominios.
  - `DynamicMatrix`: `new`, `set(rule) -> Option<DynamicAction>` (acción previa en la
    misma celda), `remove(&rule) -> Option<DynamicAction>`, `get(&rule) -> Option<DynamicAction>`,
    `rules() -> Vec<DynamicRule>`, `is_empty()`, `len()`,
    `action_for(source_host, dest_host, kind: DynamicType) -> Option<DynamicAction>`
    (sinónimo: `evaluate`), `parse_rules(&mut self, text) -> Vec<Result<DynamicRule, String>>`.
  - Precedencia en `action_for`: entre las reglas aplicables (kind igual o `All`, from/to
    compatibles) gana la de mayor especificidad: (labels de `from` que coinciden, labels
    de `to` que coinciden, tipo específico=1 vs All=0, acción Allow/Block=1 vs Noop=0);
    si hay empate Allow > Block > Noop. Sin reglas → None.
  - En `check_network`: si el documento origen está en una regla dinámica `Allow` para
    (origen, destino, tipo) → se permite la petición anulando bloqueos estáticos
    (`allowed=true`, `matched` incluye `DynamicAllow`). Si hay `Block` → bloqueada
    (`matched` incluye `DynamicBlock`), incluso si ningún filtro estático coincide.
    `Noop` no hace nada (sólo documenta la celda). El `Allow`/`Block` dinámico es
    `important`: no lo anula una excepción estática. Los flags `trusted_site` siguen
    mandando sobre todo.

### 2.4 Filtros cosméticos

- Sintaxis: `dominios##selector`, `dominios#@#selector`, `dominios#?#selector`
  (procedural), `dominios##+js(...)`, `dominios#@#+js(...)`, `dominios##^selector`.
  `dominios` opcional (vacío = genérico); lista separada por `,` con `~` para excluir;
  cada dominio coincide con él mismo y subdominios.
- Selector plano → `hide_selectors`; operadores procedurales (contienen `:has-text(`,
  `:contains(`, `:matches-css(`, `:matches-css-before(`, `:matches-css-after(`,
  `:matches-attr(`, `:matches-path(`, `:min-text-length(`, `:upward(`, `:xpath(`,
  `:watch-attr(`, `:remove(`, `:style(`, `:others(`) → `procedural_selectors`.
  Ojo: `:has(` nativo de CSS **no** es procedural.
- `+js(...)`: parsear nombre y argumentos separados por coma, respetando `\,` y `\\`;
  `name` sin `.js` final. `raw` = texto dentro de `+js(...)`.
  `#@#+js(...)` excepciones: mismo `name` (canónico vía `kuruf_resources::canonical_scriptlet`
  si existe; si no, comparación literal) y mismos `args` → elimina esa llamada.
- Resolución de scriptlets: los que existan en `kuruf-resources` van a `scriptlets` y a
  `js` (concatenación de `scriptlet_js`); los desconocidos van a `unknown_scriptlets`
  (sin JS).
- Excepciones y flags (se evalúan para la página como una petición `Document` con
  `url = document_url`, de modo que los `@@...$generichide/$specifichide/$elemhide` con
  patrón o `$domain=` coincidan con la página):
  - `@@...$elemhide` para la página → `elemhide=true`: sin hide, sin procedural, sin
    scriptlets (sí html_filters? no: vacío total).
  - `@@...$generichide` → `generichide=true`: excluir reglas genéricas de hide,
    procedural y scriptlets (las específicas de dominio siguen).
  - `@@...$specifichide` → `specifichide=true`: excluir reglas específicas de dominio
    (las genéricas siguen).
  - `#@#selector` / `#@#+js(...)` activos para el host de la página eliminan el selector
    / scriptlet correspondiente del resultado (comparación por texto exacto del selector
    o por name+args; independientemente de si la regla original era específica o genérica).
- `css`: `selector1, selector2 { display: none !important; }` (un bloque o varios; vacío
  si no hay selectores). Escapar/ignorar selectores con `{`/`}` raros para no romper CSS.
- `js` cuando hay procedurales: incluir un runtime JS propio (en
  `src/cosmetic_runtime.js` embebido con `include_str!`) que aplique los selectores
  procedurales al DOM y observe mutaciones. Implementar al menos `:has-text()`,
  `:contains()`, `:upward()`, `:xpath()`, `:matches-css()`, `:matches-attr()`,
  `:min-text-length()`; el resto debe degradar sin lanzar errores. El JS del runtime y
  los scriptlets se concatenan (IIFEs independientes, todo en try/catch).
- `html_filters`: reglas `##^...` activas (específicas + genéricas; su texto es el
  selector tras `^`); `specific` indica si tenían dominio.
- `cosmetic_for(document_url)` con URL inválida → resultado vacío por defecto.

### 2.5 Rendimiento y calidad

- Índice por tokens (o estructura equivalente) para filtros de red: el coste de
  `check_network` no debe recorrer todos los filtros. Los filtros regex y los que no
  tienen token van a cubos aparte.
- Tests de integración en `tests/` (red, cosmética, scriptlets, matriz dinámica,
  precedencia, badfilter, removeparam, csp, redirect, `$domain`, third-party con psl,
  casos límite). Incluir una prueba de carga con ~10.000 filtros sintéticos que valide
  resultados y sea rápida (sin `#[ignore]`).
- `cargo test -p kuruf-resources -p kuruf-adblock` debe pasar en verde.

---

## 3. `kuruf-privacy` y `kuruf-config` (agente B)

### 3.1 `kuruf-privacy`

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReferrerPolicy { Off, CrossOriginStrict, SameOrigin, StripAll }

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClientHintsMode { Allow, Minimize, Disable }

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    pub enabled: bool,                   // true
    pub strip_tracking_params: bool,     // true
    pub extra_params: Vec<String>,       // []
    pub allow_params: Vec<String>,       // []
    pub referrer_policy: ReferrerPolicy, // CrossOriginStrict
    pub send_gpc: bool,                  // true
    pub send_dnt: bool,                  // false
    pub client_hints: ClientHintsMode,   // Minimize
    pub https_upgrade: bool,             // false
    pub strip_tracking_headers: bool,    // true
    pub hardening_js: bool,              // true
    pub disable_webrtc: bool,            // false
}
impl Default for PrivacyConfig { ... } // valores comentados arriba

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivacyChange { pub kind: PrivacyChangeKind, pub detail: String }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrivacyChangeKind { RemovedParam, RewroteReferrer, RemovedReferrer, AddedGpc, AddedDnt, StrippedHeader, UpgradedHttps }
impl PrivacyChangeKind { pub fn as_str(&self) -> &'static str; } // "removed-param", "rewrote-referrer", "removed-referrer", "added-gpc", "added-dnt", "stripped-header", "upgraded-https"

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SanitizedRequest {
    pub url: String,                        // URL final (params limpiados, https si upgrade)
    pub headers: Vec<(String, String)>,     // cabeceras finales completas a enviar
    pub changes: Vec<PrivacyChange>,
    pub url_changed: bool,
    pub upgraded: bool,
}

impl PrivacyEngine {
    pub fn new(config: PrivacyConfig) -> Self;
    pub fn config(&self) -> &PrivacyConfig;
    pub fn set_config(&mut self, config: PrivacyConfig);
    pub fn tracking_params() -> &'static [&'static str];
    pub fn is_tracking_header(name: &str) -> bool; // case-insensitive
    /// Limpia parámetros de tracking de una URL http(s) (sin tocar https_upgrade).
    /// Devuelve (url_limpia, nombres_eliminados).
    pub fn clean_url(&self, url: &str) -> (String, Vec<String>);
    /// Pipeline completo. `document_url` = página origen (para referer y third-party);
    /// `incoming_headers` = cabeceras originales. Si `!config.enabled`, devuelve
    /// url y cabeceras tal cual, sin cambios.
    pub fn sanitize_request(&self, url: &str, document_url: Option<&str>, incoming_headers: &[(String, String)]) -> SanitizedRequest;
    /// JS de hardening para inyectar al inicio del documento ("" si está desactivado).
    pub fn hardening_js(&self) -> String;
}
```

Comportamiento:

- **Parámetros**: lista base propia (al menos): `utm_source`, `utm_medium`,
  `utm_campaign`, `utm_term`, `utm_content`, `utm_id`, `utm_name`, `utm_cid`,
  `utm_reader`, `utm_referrer`, `utm_social`, `utm_social-type`, `utm_brand`,
  `utm_pubreferrer`, `utm_swu` (y cualquier `utm_*` por prefijo), `fbclid`, `gclid`,
  `gbraid`, `wbraid`, `dclid`, `gclsrc`, `dclid`, `msclkid`, `twclid`, `ttclid`,
  `li_fat_id`, `mc_cid`, `mc_eid`, `yclid`, `_openstat`, `igshid`, `mkt_tok`,
  `vero_id`, `vero_conv`, `oly_enc_id`, `oly_anon_id`, `rb_clickid`, `s_cid`,
  `wickedid`, `epic_mid`, `epic_rid`, `epic_ses`, `irclickid`, `mtm_source`,
  `mtm_medium`, `mtm_campaign`, `mtm_content`, `mtm_cid`, `mtm_group`, `mtm_placement`,
  `pk_source`, `pk_medium`, `pk_campaign`, `pk_content`, `pk_kwd`, `pk_cid`,
  `hsa_acc`, `hsa_cam`, `hsa_grp`, `hsa_ad`, `hsa_src`, `hsa_tgt`, `hsa_kw`, `hsa_mt`,
  `hsa_net`, `hsa_ver`. Prefijos: `utm_`, `hsa_`, `pk_`, `mtm_`. Comparación
  case-insensitive y sobre el nombre decodificado (`url::form_urlencoded`). Nunca
  quitar `allow_params` (case-insensitive) ni parámetros que no sean de la lista/extra.
  `extra_params` añade nombres exactos. Conservar orden y duplicados del resto, el
  fragmento y el resto de la URL. Si no se quita nada, devolver la URL original
  exacta (sin re-serializar). Funciona con URLs relativas/malformadas → sin cambios.
- **HTTPS upgrade** (solo si `https_upgrade` y `enabled`): `http://` → `https://`
  salvo hosts loopback (`localhost`, `*.localhost`, `127.0.0.1`, `[::1]`). Marca
  `upgraded=true` y `PrivacyChangeKind::UpgradedHttps`.
- **Referer** (sobre `document_url` y la URL final; el tercero se decide por dominio
  registrable con `psl`, fallback por etiquetas):
  - `Off`: no tocar.
  - `CrossOriginStrict`: si same-site (mismo eTLD+1) conservar; si cross-site dejar solo
    el origen (`esquema://host[:puerto]/`); si la URL final es `http://` estando el
    documento en `https://` → quitar. (El Referer entrante se recalcula desde
    `document_url`; si no hay `document_url`, se deja el `Referer` entrante tal cual.)
  - `SameOrigin`: mismo origen → conservar; distinto → quitar.
  - `StripAll`: quitar siempre el `Referer`.
  - Quitar `Referer` = `RemovedReferrer`; reescribir = `RewroteReferrer`.
- **GPC/DNT**: si `send_gpc` → fijar `Sec-GPC: 1` (reemplaza si existe; `AddedGpc`).
  Si `send_dnt` → fijar `DNT: 1` (`AddedDnt`); si es false, quitar `DNT` entrante? No:
  dejarlo salvo que `send_dnt=false` y viniera en las cabeceras → se elimina (privacidad).
  Documentar.
- **Cabeceras de rastreo** (`strip_tracking_headers`): eliminar `X-Client-Data`,
  `X-Chrome-Connected`, `X-Chrome-Variations` (case-insensitive) → `StrippedHeader`.
- **Client hints**: `Allow` no toca. `Minimize`: quita las de alta entropía
  (`sec-ch-ua-full-version`, `sec-ch-ua-full-version-list`, `sec-ch-ua-arch`,
  `sec-ch-ua-bitness`, `sec-ch-ua-model`, `sec-ch-ua-platform-version`,
  `sec-ch-ua-wow64`, `sec-ch-ua-form-factors`). `Disable`: quita toda cabecera que
  empiece por `sec-ch-ua`. → `StrippedHeader`.
- **hardening_js**: si `!enabled || !hardening_js` → "". Si no, IIFE con try/catch:
  `navigator.globalPrivacyControl` = true (si `send_gpc`, vía defineProperty en
  `Navigator.prototype` con fallback a la instancia); `navigator.doNotTrack` = "1"
  (si `send_dnt`); si `disable_webrtc`, anular `RTCPeerConnection`,
  `webkitRTCPeerConnection`, `mozRTCPeerConnection` (asignar `undefined`).
- Dependencias permitidas: `url`, `psl`, `serde`, `regex` si hace falta. `thiserror` opcional.
- Tests unitarios e integración con casos reales (utm/fbclid, allow_params, duplicados,
  fragmentos, referers, GPC, client hints, upgrade, deshabilitado, JS resultante).

### 3.2 `kuruf-config`

Depende de `kuruf-privacy` (para `PrivacyConfig`), `serde`, `toml`, `thiserror` opcional.

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub privacy: PrivacyConfig,
    pub filters: FiltersConfig,
    pub lists: ListsConfig,
    pub proxy: ProxyConfig,
    pub storage: StorageConfig,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig { pub locale: String /* "es" */, pub theme: String /* "kuruf-dark" */ }
// theme: "kuruf-dark" | "kuruf-light" | "system"
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FiltersConfig {
    pub enabled: bool,               // true
    pub dynamic_rules: Vec<String>,  // []  (líneas "My rules" de la matriz dinámica)
    pub trusted_sites: Vec<String>,  // []  (hosts donde TODO el filtrado se desactiva)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Subscription { pub id: String, pub title: String, pub url: String }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListsConfig {
    pub auto_update: bool,               // true
    pub update_interval_hours: u32,      // 24 (validado: 1..=720)
    pub enabled: Vec<String>,            // ["kuruf-internal","ublock-filters","ublock-privacy","ublock-badware","ublock-quick-fixes","ublock-unbreak","easylist","easyprivacy","pgl","urlhaus"]
    pub extra_subscriptions: Vec<Subscription>, // []
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxyConfig {
    pub listen: String,            // "127.0.0.1:8787"
    pub inject_cosmetics: bool,    // true
    pub inject_scriptlets: bool,   // true
    pub ca_dir: Option<String>,    // None => <data_dir>/ca
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageConfig { pub data_dir: Option<String> } // None => carpeta por defecto

#[derive(Debug)]
pub enum ConfigError { Io(std::io::Error), Parse(toml::de::Error), Serialize(toml::ser::Error), Invalid(String) }

impl Config {
    pub fn load(path: &std::path::Path) -> Result<Config, ConfigError>; // si no existe => Config::default()
    pub fn from_toml_str(s: &str) -> Result<Config, ConfigError>;
    pub fn to_toml_string(&self) -> Result<String, ConfigError>;
    pub fn save(&self, path: &std::path::Path) -> Result<(), ConfigError>; // crea dirs; escritura atómica
    pub fn validate(&mut self) -> Result<(), Vec<String>>; // corrige rangos/valores inválidos (intervalo, listen parseable, tema, locale vacío); devuelve avisos
    pub fn default_data_dir() -> std::path::PathBuf; // env KURUF_DATA_DIR > %APPDATA%\Kuruf | ~/.local/share/kuruf | ~/Library/Application Support/Kuruf
    pub fn data_dir(&self) -> std::path::PathBuf;
    pub fn lists_dir(&self) -> std::path::PathBuf;   // data_dir/lists
    pub fn profile_dir(&self) -> std::path::PathBuf; // data_dir/profile
    pub fn ca_dir(&self) -> std::path::PathBuf;      // proxy.ca_dir o data_dir/ca
    pub fn default_config_path() -> std::path::PathBuf; // data_dir/config.toml
}
impl Default for Config { ... } // usa los valores comentados arriba
```

- TOML con secciones `[general] [privacy] [filters] [lists] [proxy] [storage]`.
  Campos desconocidos se ignoran; campos faltantes usan defaults (`#[serde(default)]`).
- Tests: ida y vuelta TOML, defaults, archivo inexistente, TOML parcial, valores
  inválidos corregidos por `validate`, `KURUF_DATA_DIR` (cuidado con tests en paralelo:
  no depender de variables de entorno globales; usar `data_dir` con `storage.data_dir`
  para los tests).

---

## 4. `kuruf-lists` (agente C)

Depende de `serde`, `serde_json`, `sha2`, `hex`, `ureq` (v2 con `default-features=false,
features=["tls"]`; si `ring`/`gcc` da problemas, avisar en el reporte) y `thiserror` opcional.
No depende de otros crates del workspace.

```rust
pub const INTERNAL_ID: &str = "kuruf-internal";
pub fn internal_list_text() -> &'static str; // include_str!("../assets/kuruf-internal.txt")

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListEntry {
    pub id: String, pub title: String, pub description: String,
    pub url: Option<String>,      // None para la lista interna
    pub homepage: Option<String>, pub group: String, pub license: String,
    pub default_enabled: bool, pub internal: bool,
}

pub struct Catalog { /* Vec<ListEntry> */ }
impl Catalog {
    pub fn builtin() -> &'static Catalog; // OnceLock; incluye las entradas del catálogo base
    pub fn entry(&self, id: &str) -> Option<&ListEntry>;
    pub fn entries(&self) -> &[ListEntry];
    pub fn default_enabled_ids(&self) -> Vec<String>;
    pub fn with_extra(&self, extra: &[(String, String, String)]) -> Catalog; // (id,title,url) de suscripciones del usuario
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListMeta {
    pub id: String, pub url: Option<String>, pub fetched_at_unix: u64,
    pub sha256: String, pub bytes: usize, pub etag: Option<String>, pub last_modified: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListSnapshot { pub meta: ListMeta, pub text: String }

pub struct ListStore { /* dir */ }
impl ListStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self;
    pub fn dir(&self) -> &Path;
    pub fn snapshot(&self, id: &str) -> Option<ListSnapshot>; // id interno: siempre disponible con meta sintética si no está en disco
    pub fn save(&self, snapshot: &ListSnapshot) -> std::io::Result<()>; // atómico (tmp + rename), crea el directorio
    pub fn remove(&self, id: &str) -> std::io::Result<()>;
    pub fn metas(&self) -> Vec<ListMeta>;
    pub fn cached_ids(&self) -> Vec<String>;
}

pub fn now_unix() -> u64;
pub fn sha256_hex(bytes: &[u8]) -> String;

#[derive(Debug)]
pub enum FetchError { Network(String), Http { status: u16, reason: String }, TooLarge(usize), InvalidUrl(String), Io(std::io::Error) }
// impl Display + std::error::Error

#[derive(Clone, Debug)]
pub struct Fetcher { pub timeout_secs: u64, pub max_bytes: usize, pub user_agent: String }
impl Default for Fetcher { ... } // 30s, 16 MiB, "Kuruf/0.1 (+https://github.com/peputogamer2/kuruf)"
impl Fetcher {
    pub fn new() -> Self;
    pub fn fetch_text(&self, url: &str) -> Result<String, FetchError>;
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateReport {
    pub updated: Vec<String>,          // descargadas y guardadas (aunque el contenido no cambie: fetched_at se refresca)
    pub failed: Vec<(String, String)>, // (id, error)
    pub skipped: Vec<String>,          // internas o sin URL
}

/// Actualiza las listas indicadas (ids del catálogo). La lista interna se salta.
/// Si una descarga falla, conserva la caché anterior. Nunca entra en pánico.
pub fn update_lists(catalog: &Catalog, store: &ListStore, fetcher: &Fetcher, ids: &[String]) -> UpdateReport;
```

Catálogo base (ids estables; el agente verifica las URLs con peticiones reales y las
corrige si hiciera falta, dejando constancia en el reporte):

| id | qué es | default |
|---|---|---|
| `kuruf-internal` | lista propia incluida en `assets/kuruf-internal.txt` | sí |
| `ublock-filters` | uBO filters (uAssets) | sí |
| `ublock-privacy` | uBO privacy | sí |
| `ublock-badware` | uBO badware risks | sí |
| `ublock-quick-fixes` | uBO quick fixes | sí |
| `ublock-unbreak` | uBO unbreak | sí |
| `ublock-annoyances` | uBO annoyances | no |
| `easylist` | EasyList | sí |
| `easyprivacy` | EasyPrivacy | sí |
| `pgl` | Peter Lowe's ad server list (formato adblockplus) | sí |
| `urlhaus` | URLhaus malicious URL blocklist | sí |

Verificar en vivo `https://raw.githubusercontent.com/gorhill/uBlock/master/assets/assets.json`
o el repo `uBlockOrigin/uAssets` para las URLs vigentes de uAssets, y las URLs de
EasyList / Peter Lowe / URLhaus. Guardar en el catálogo la URL final verificada.

`assets/kuruf-internal.txt`: lista propia (GPL-3.0-or-later, ~60–120 reglas) con
bloqueos de telemetría/analítica/anuncios muy conocidos (`||google-analytics.com^$third-party`,
`||googletagmanager.com^$third-party`, `||doubleclick.net^$third-party`,
`||googlesyndication.com^$third-party`, `||googleadservices.com^$third-party`,
`||scorecardresearch.com^$third-party`, `||hotjar.com^$third-party`, `||clarity.ms^$third-party`,
`||facebook.net^$third-party` con cuidado, etc.), algunas reglas cosméticas genéricas
seguras, `##+js(nowebrtc)`? (solo si no rompe), y comentarios de cabecera. Todas las
reglas deben ser sintaxis soportada por el contrato de `kuruf-adblock` (nada de opciones
no soportadas como `$cookie`, `$header`, `$popup`). La lista interna se usa como
prueba de integración: el agente A puede validarla cuando esté.

- Tests offline: catálogo (ids únicos, defaults existen, `with_extra`), store
  (save/snapshot/remove/atómicos, interno siempre presente), sha256, `Fetcher` contra
  un `TcpListener` local que sirva HTTP (200, 404, cuerpo > max_bytes → `TooLarge`),
  `update_lists` con un fetcher inyectado: para poder testear sin red, define además:
  ```rust
  pub fn update_lists_with<F>(catalog: &Catalog, store: &ListStore, ids: &[String], fetch: &mut F) -> UpdateReport
  where F: FnMut(&str) -> Result<String, FetchError>;
  ```
  y que `update_lists` llame a `update_lists_with` usando `fetcher.fetch_text`.

---

## 5. `kuruf-engine` (integrador — no editar por agentes)

```rust
pub use kuruf_adblock::{Request, RequestType, NetworkDecision, MatchedFilter, MatchKind, FilterEngine, ListStats, EngineStats, DynamicRule, DynamicAction, DynamicType, DynamicMatrix};
pub use kuruf_config::{Config, ...};
pub use kuruf_privacy::{PrivacyConfig, ReferrerPolicy, ClientHintsMode, ...};

#[derive(Clone, Debug)]
pub struct ShieldRequest { pub url: String, pub document_url: Option<String>, pub request_type: RequestType, pub method: String, pub headers: Vec<(String, String)> }
impl ShieldRequest { pub fn get(url: impl Into<String>, document_url: Option<String>, request_type: RequestType) -> Self; }

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VerdictAction { Allow, Block, Redirect }

#[derive(Clone, Debug)]
pub struct ShieldVerdict {
    pub action: VerdictAction,
    pub url: String,                      // URL final saneada (params, https upgrade, removeparam)
    pub headers: Vec<(String, String)>,   // cabeceras finales
    pub csp: Vec<String>,
    pub redirect: Option<String>,         // token de recurso si action == Redirect
    pub matched: Vec<MatchedFilter>,
    pub blocked_by: Option<String>,       // filtro o regla causante
    pub trusted_site: bool,
    pub changes: Vec<String>,             // cambios de privacidad / red legibles
}

#[derive(Clone, Debug)]
pub struct PageInjection { pub css: String, pub js: String, pub trusted: bool, pub counts: kuruf_adblock::CosmeticCounts, pub html_filters: Vec<kuruf_adblock::HtmlFilter> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ShieldStats { pub requests_total: u64, pub blocked_total: u64, pub redirected_total: u64, pub modified_total: u64, pub pages_total: u64, pub blocks_by_list: Vec<(String, u64)>? }

pub struct Shield { /* ... Send + Sync */ }
impl Shield {
    /// Construye con config + textos de listas (id, texto). No añade la lista interna
    /// automáticamente. Aplica config.filters.dynamic_rules y trusted_sites.
    pub fn from_config(config: &Config, lists: &[(String, String)]) -> Shield;
    /// Igual que from_config pero añade `kuruf-lists::internal_list_text()` si no viene.
    pub fn from_config_with_internal(config: &Config, lists: &[(String, String)]) -> Shield;
    pub fn check(&self, req: &ShieldRequest) -> ShieldVerdict;
    pub fn page_injection(&self, page_url: &str) -> PageInjection;
    pub fn stats(&self) -> ShieldStats;
    pub fn reset_stats(&self);
    pub fn is_trusted(&self, url: &str) -> bool;
    pub fn adblock(&self) -> &FilterEngine;
    pub fn set_dynamic_rules_text(&self, text: &str) -> Vec<Result<DynamicRule, String>>;
    pub fn dynamic_rules(&self) -> Vec<DynamicRule>;
}
```

Orden de `check`:
1. `trusted` (config.filters.trusted_sites o `@@...$document`) o `!filters.enabled` → no se
   bloquea; la privacidad sí se aplica; `trusted_site` indica el caso.
2. Privacidad (`PrivacyEngine::sanitize_request(url, document_url, headers)`).
3. Adblock (`check_network` con URL ya saneada) → decisión (block/redirect/csp/removeparam/dinámicos).
   Si hay `blocked`/`redirect` → veredicto Block/Redirect (no hace falta aplicar removeparam,
   pero sí devolver `url` saneada por privacidad). Si no, aplicar `apply_remove_params`
   sobre la URL saneada (y recalcular? basta concatenar: aplicar removeparam antes de
   volver a sanitizar parámetros no es necesario; documentar orden).
   `csp` se devuelve siempre que no esté bloqueado.
4. Estadísticas atómicas.

`page_injection`: si `!filters.enabled` o sitio de confianza (trusted_sites o
`@@...$document` evaluado sobre page_url como documento) → solo hardening JS de
privacidad si corresponde, `trusted=true`. Si no, `cosmetic_for(page_url)` + hardening
JS al inicio + (si hay css) css. `html_filters` se propagan.

`kuruf-ffi`, `kuruf-cli` y `kuruf-proxy` consumen esta API.

---

## 6. `kuruf-proxy` (agente E, ola 2) y `kuruf-ui` (agente F, ola 2)

Los encargos completos están en `swarm/briefs/agente-e-proxy.md` y
`swarm/briefs/agente-f-ui.md`. Contrato mínimo:

```rust
// kuruf-proxy
#[derive(Clone, Debug)]
pub struct ProxyOptions {
    pub listen: std::net::SocketAddr,
    pub inject_cosmetics: bool,   // inyectar CSS cosmético en HTML
    pub inject_scriptlets: bool,  // inyectar el JS de página (hardening + procedurales + scriptlets)
    pub ca_dir: std::path::PathBuf,
}
#[derive(Clone, Debug)]
pub struct CaInfo {
    pub cert_path: std::path::PathBuf,
    pub key_path: std::path::PathBuf,
    pub cert_pem: String,
    pub fingerprint_sha256: String,     // hex mayúsculas/minúsculas del SHA-256 del DER del certificado
    pub spki_sha256_base64: String,     // hash SPKI en base64 estándar (para --ignore-certificate-errors-spki-list)
}
#[derive(Debug)]
pub enum ProxyError { Io(std::io::Error), Tls(String), Cert(String), Bind(String), Other(String) }
// impl Display + std::error::Error

pub fn ensure_ca(ca_dir: &std::path::Path) -> Result<CaInfo, ProxyError>;
pub fn run(shield: std::sync::Arc<kuruf_engine::Shield>, options: ProxyOptions) -> Result<(), ProxyError>;
// bloqueante; crea el runtime tokio dentro. También debe existir el bin `kuruf-proxy`
// (--config PATH? --listen ADDR --no-cosmetics --no-scriptlets) que carga config + listas
// cacheadas + lista interna y llama a run().
```
