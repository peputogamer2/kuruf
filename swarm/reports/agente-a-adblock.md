# Informe — Agente A (`kuruf-resources` + `kuruf-adblock`)

Fecha: 2026-12-30. Contrato seguido: `docs/CONTRACTS.md` §1 y §2 (incluida la
aclaración del integrador sobre `$redirect-rule` y la evaluación de flags
cosméticos de página como petición `Document` con `url = document_url`).

## 1. Qué se implementó

### `crates/kuruf-resources`

- `src/lib.rs`: API pública del contrato (`ResourceKind`, `ScriptletDef`,
  `scriptlets()`, `has_scriptlet()`, `canonical_scriptlet()`, `scriptlet_js()`,
  `RedirectResource`, `redirects()`, `redirect()`), más el catálogo de recursos.
- `src/scriptlets/*.js`: 17 scriptlets propios (sin código de uBO), cada uno
  embebido con `include_str!` y envuelto por `scriptlet_js` en
  `(function(){try{ var a=[...]; <cuerpo> }catch(e){}})();`.
  - `abort-on-property-read` (`aopr`), `abort-on-property-write` (`aopw`),
    `abort-current-script` (`acis`), `set-constant` (`set`),
    `prevent-setTimeout` (`no-setTimeout-if`, `nostif`, ...),
    `prevent-setInterval` (`no-setInterval-if`, `nosiif`, ...),
    `prevent-fetch`, `prevent-xhr`, `json-prune`, `remove-cookie`
    (`cookie-remover`), `set-cookie`, `noeval` (`silent-noeval`), `nowebrtc`,
    `prevent-addEventListener`, `remove-node-text` (`rmnt`),
    `disable-newtab-links`, `prevent-window-open` (`nowoif`,
    `window.open-defuser`).
  - Alias del contrato + `.js` del nombre canónico y algunos alias habituales
    de uBO. Resolución sin distinguir mayúsculas y con o sin `.js`.
  - Argumentos serializados con `serde_json` y con `<`, `>`, `&`, U+2028 y
    U+2029 escapados (`\u003c`, ...) para que nunca aparezca `</script>`.
- Recursos neutered: `noopjs` (JS vacío), `noop.txt`, `noop.html`, `noop.css`,
  `noop.json` (`{}`), `noop.xml`, `noop.gif` (GIF89a 1x1 transparente de 43
  bytes, LZW verificado), `noop.png` (PNG 1x1 RGBA transparente de 68 bytes,
  zlib+CRC32 generados y verificados), `noop.svg`, `noop-vast2.xml` (VAST 2.0
  mínimo), `noop-vmap1.0.xml` (VMAP 1.0 mínimo).
  - Alias: `google-analytics_analytics.js`, `googletagservices_gpt.js`,
    `googletagmanager_gtm.js`, `amazon-adsystem.com/aax2/amzn_ads.js` → `noopjs`;
    `noopframe` → `noop.html`; `nooptext`, `empty` → `noop.txt`; etc.
  - Fallback por extensión (`.js .css .gif .png .html .htm .json .xml .txt
    .svg`, ignorando query/fragmento); desconocido sin extensión conocida
    (`noop-1s.mp4`, `video.mp4`) → `None`.

### `crates/kuruf-adblock`

- `src/lib.rs`: tipos públicos del contrato y `FilterEngine` (`Send + Sync`).
  Las listas se guardan ya parseadas; `add_filter_list` / `remove_filter_list`
  / `finalize` reconstruyen índices al instante (consultable sin `finalize`).
  La matriz dinámica vive en `RwLock<DynamicMatrix>` con `&self`.
- `src/parser.rs`: parser de filtros de red (`@@`, regex `/.../` con cierre
  escapado, opciones tras el último `$` con tratamiento especial de regex,
  tipos, `third-party`/`first-party`, `domain`/`from`, `denyallow`,
  `important`, `match-case`, `badfilter`, `redirect`, `redirect-rule`, `empty`,
  `csp`, `removeparam`, `generichide`/`ghide`, `specifichide`/`shide`,
  `elemhide`/`ehide`, `genericblock`); el resto → `unsupported`. `badfilter`
  usa una clave canónica (patrón + opciones sin `badfilter` ordenadas) y se
  procesa en cada reconstrucción sobre todas las listas.
- `src/pattern.rs`: patrones propios sin regex por filtro: `||` (ancla a
  dominio/sudominios, con límites de host y userinfo), `|` izquierda/derecha,
  `*`, `^` (separador; también fin de URL), case-insensitive salvo
  `$match-case`; regex `/.../` compiladas una sola vez con `regex`. Extracción
  de 4-gramas de las secuencias alfanuméricas literales.
- `src/network.rs`: índice invertido por 4-gramas. Cada filtro se indexa bajo
  un único 4-grama elegido como el menos frecuente del corpus (frecuencia de
  documento calculada al reconstruir); los filtros regex y los que no tienen
  ningún 4-grama literal (patrones cortos, sólo comodines) van a un cubo
  `fallback` que se recorre siempre. `check_network` sólo visita los cubos de
  los 4-gramas de la URL pedida (más `fallback`), nunca todos los filtros.
  Evaluación de precedencia, `$redirect`/`$redirect-rule` (semántica
  actualizada), `$csp` + excepciones, `$removeparam` + excepciones,
  `$document` (sitio de confianza), `$elemhide`/`$generichide`/
  `$specifichide`/`$genericblock`, y matriz dinámica.
- `src/cosmetic.rs` + `src/cosmetic_runtime.js`: parser cosmético (`##`,
  `#@#`, `#?#`, `##+js(...)`, `#@#+js(...)`, `##^`, `#$#`/`#%#` y `#@?#` →
  unsupported), índice genérico + mapa por dominio positivo (se consultan los
  sufijos del host), excepciones `#@#` por selector exacto o por
  nombre canónico + args, resolución de scriptlets con `kuruf-resources`,
  CSS `sel, sel2 { display: none !important; }` (se ignoran selectores con
  `{`/`}`), filtros HTML y runtime procedural propio con `MutationObserver`
  que implementa `:has-text`, `:contains`, `:min-text-length`, `:upward`,
  `:xpath`, `:matches-css`/`-before`/`-after`, `:matches-attr`, `:matches-path`,
  `:style`, `:remove` y degrada sin error en `:watch-attr`/`:others`.
- `src/dynamic.rs`: `DynamicType`, `DynamicAction`, `DynamicRule` (`Display`,
  `FromStr`), `DynamicMatrix` (`new`, `set`, `remove`, `get`, `rules`,
  `is_empty`, `len`, `action_for`, `evaluate`, `parse_rules`) con precedencia
  por especificidad `(etiquetas from, etiquetas to, tipo específico vs All,
  Allow/Block vs Noop)` y desempate `Allow > Block > Noop`.
- `src/removeparam.rs`: `apply_remove_params` (cirugía sobre la URL cruda:
  conserva orden/duplicados/fragmento y devuelve la URL original exacta si no
  hay cambios; parámetros decodificados con `form_urlencoded`; literales
  case-insensitive; regex tal cual; `pattern=None` quita todos salvo
  excepciones que coincidan) y `regex_is_valid`.
- `src/util.rs`: extracción de host tolerante (URLs inválidas no panic),
  dominio registrable con `psl` (+ fallback IP/localhost/etiquetas), listas de
  dominios con positivos/negativos/`*`.

## 2. Decisiones de diseño y ambigüedades resueltas

- **`$redirect-rule` (aclaración del integrador)**: `$redirect=token` bloquea y
  aporta token; `$redirect-rule=token` no bloquea ni redirige por sí solo y no
  aparece en `matched` salvo que la petición acabe bloqueada. Si hay bloqueo,
  gana el token de un `$redirect`; si no, el del primer `$redirect-rule`. Una
  excepción que anula el bloqueo (o `$document`) anula la redirección. Un
  bloqueo dinámico también habilita el `$redirect-rule` (fiel a uBO).
- **Flags de página**: `$document`, `$elemhide`, `$generichide`,
  `$specifichide` y `$genericblock` se evalúan contra la página
  (`document_url` si existe, si no `url`) como petición `Document` sintética
  con `url = página` y `document_url = página` (así `$domain=` en la excepción
  mira al host de la página). `$genericblock` desactiva los filtros de bloqueo
  sin `$domain=` (`blocking && domains.is_none()`); no afecta a excepciones.
- **`$csp` / `$removeparam` no bloquean**: son filtros modificadores. Las
  excepciones `@@...$csp` / `@@...$removeparam` solo actúan sobre su
  modificador (no son `Allow` de red). `matched` las documenta como `Csp` /
  `RemoveParam` (positivas) o `Allow` (excepciones).
- **`$document`**: devuelve `trusted_site = true`, `blocked = false`,
  `allowed = false`, sin redirect/csp/removeparam; `matched` contiene solo las
  excepciones de página `Allow` aplicables. En `cosmetic_for` un sitio de
  confianza devuelve resultado vacío.
- **`allowed`**: `true` cuando una excepción normal aplica (aunque no hubiera
  bloqueo), cuando una excepción `$important` gana, o cuando una regla
  dinámica `Allow` aplica. Con bloqueo `$important` + excepción normal queda
  `allowed = false`.
- **Regla dinámica `Allow`**: además de anular bloqueos/redirecciones estáticas,
  limpia `csp` y `remove_params` (la petición "se permite"); las entradas
  estáticas siguen en `matched` junto a `DynamicAllow`.
- **Regla dinámica `Block`**: es `important`; gana a excepciones estáticas
  (incluidas `$important`). `Noop` no altera nada ni se añade a `matched`.
  `matched` de dinámicos usa `list_id = "dynamic"` y `text = Display` de la
  celda ganadora.
- **`from`/`to` dinámicos**: `from` se compara con el host del documento origen
  (`document_url`) y `to` con el host de la petición. Host vacío (URL inválida
  o sin `document_url`) solo casa con `*` (`None`). Empates exactos de
  puntuación (raro entre celdas distintas) se resuelven `Allow > Block > Noop`.
- **Opciones tras `$`**: se aplica la regla del último `$`, pero si ese `$`
  está dentro de un valor regex (p. ej. `$removeparam=/utm_$/` o `/^a,b$/`) se
  retrocede al `$` anterior cuyo sufijo parece lista de opciones; las comas
  dentro de valores `/regex/` no parten opciones. Si nada parece opciones se
  aplica literalmente el último `$` (así `$desconocida` sigue siendo
  `unsupported`).
- **Regex inválida**: en patrón `/.../` o en `$removeparam=/.../` cuenta como
  `errors` y el filtro se descarta (sin pánico). `$badfilter` cuenta como
  filtro de red válido en `ListStats` (y no se cuenta en `badfilters`, que se
  reserva para filtros malformados: patrón/selector vacío, `+js` inválido,
  `$domain=` vacío, `$denyallow=` inválido).
- **`ListStats.lines`** = `str::lines().count()`; `network` = filtros de red
  válidos no `@@`; `exceptions` = `@@` válidos; `cosmetic` = ocultación plana +
  procedurales `#?#`; `scriptlets` = `##+js`; `html_filters` = `##^`;
  `cosmetic_exceptions` = `#@#` (selector y `+js`).
- **`EngineStats`**: `network_filters` = filtros de red activos tras
  `$badfilter` (incluidas excepciones); `cosmetic_filters` = ocultación
  (planas+procedurales); `scriptlet_filters`, `html_filters`; `dynamic_rules` =
  celdas de la matriz. `ListStats` conserva los conteos de parseo de cada lista.
- **`RemoveParam.raw`**: valor tal como se escribió (`""` sin valor,
  `utm_source`, `/^utm_/` con barras para regex). El motor de Kürüf lo usa para
  el mensaje `removed-param`.
- **`HtmlFilter.raw`**: línea original completa del filtro.
- **`CosmeticCounts`**: `hide`/`procedural`/`scriptlets`/`html` = longitudes de
  las listas resultantes; `exceptions_applied` = reglas activas eliminadas por
  excepciones `#@#`.
- **Cosmética específica vs genérica**: `specific = hay dominios positivos`
  (`~foo.com##...` con solo negativos es genérica). `$generichide` excluye
  reglas genéricas (hide, procedural, scriptlets y HTML) y `$specifichide` las
  específicas; `$elemhide` vacía todo. Las excepciones `#@#` no se ven
  afectadas por `$generichide`/`$specifichide` (ya son excepciones).
- **Scriptlets**: whitespace recortado en nombre y argumentos; `raw` es el
  texto exacto dentro de `+js(...)`; se deduplican llamadas con misma
  identidad canónica + args; los desconocidos van a `unknown_scriptlets` sin
  JS. `set-cookie` escribe `document.cookie` una vez al ejecutarse
  (document-start); `remove-cookie` barre varias veces (inicio,
  DOMContentLoaded, load y hasta 4 veces por segundo) probando paths/dominios;
  `prevent-setTimeout`/`prevent-setInterval` sin argumentos son no-op;
  `prevent-window-open` con `delay` retrasa el parcheo; `disable-newtab-links`
  anula `window.open`, intercepta clics en `a[target=_blank]` en captura con
  `preventDefault` y navega con `location.assign`.
- **URL inválida en `check_network`**: no hay pánico; se intenta extraer host
  de forma tolerante (esquema `://`, `//host`, `host/path`) y los patrones
  literales pueden seguir casando sobre la cadena cruda. `$domain=`,
  `$third-party`/`$first-party` y `denyallow` degradan a "no coincide" sin host.
- **Idioma/codificación**: comparaciones de patrón byte a byte con
  case-folding ASCII; dominios de filtro se normalizan a minúsculas (IDN con
  Unicode no se convierte a punycode; limitación documentada).

## 3. Tests y resultados

Comando: `cargo test -p kuruf-resources -p kuruf-adblock` → **todo en verde**
(Rust 1.101.0, host `x86_64-pc-windows-gnu`, sin warnings).

- `kuruf-resources` (14 tests de integración + 1 doctest):
  - `tests/resources.rs` (13): catálogo de 17 scriptlets, alias del contrato,
    `canonical_scriptlet`/`has_scriptlet`, rechazo de desconocidos, forma
    IIFE+try/catch, escapado de argumentos peligrosos, `node --check` del lote
    completo de JS generado (todos los scriptlets con 5 juegos de args; se
    omite si no hay Node), recursos neutered, alias uBO, fallback por
    extensión, validez de GIF89a/PNG (firmas, IHDR/IEND/CRC), XML/SVG/JSON/HTML.
  - `tests/scriptlet_behavior.rs` (1): ejecuta el JS generado en Node sobre un
    entorno simulado y comprueba comportamiento de `set-constant` (bool, lazy,
    asFunction, asCallback, emptyObj, noopPromise, noopFunc), `aopr`/`aopw`,
    `acis`, `prevent-setTimeout` (needle, delay, numérico, sin args),
    `prevent-setInterval`, `prevent-fetch` (parcial, total, body),
    `prevent-xhr` (simulación, eventos, pass-through), `json-prune` (parse,
    anidado, arrays `-`, required, `Response.json`), `noeval`, `nowebrtc`,
    `prevent-window-open`, `disable-newtab-links` (clic), 
    `prevent-addEventListener`, `remove-cookie`, `set-cookie`.
- `kuruf-adblock` (101 tests de integración + 1 doctest):
  - `tests/network.rs` (20): `||`/separadores/subdominios, wildcards y anclas,
    case-insensitive y `$match-case`, regex y regex inválidas, `/a$b/`,
    tipos, helpers `RequestType`, third-party con PSL (`co.uk`, `github.io`,
    IPs, `localhost`), `$domain=` (positivos/negativos/`*`), `from=`,
    `denyallow`, excepciones y `matched`, `$important`, `$badfilter` entre
    listas (y con excepciones), opciones no soportadas y filtros malformados,
    stats/gestión de listas, consulta sin `finalize`, URL vacía/inválida.
  - `tests/precedence.rs` (10): `$document` → `trusted_site`, `$genericblock`,
    flags de página en `NetworkDecision`, `$domain=` en excepción, `$important`
    en bloqueos y excepciones, excepción sola, tercera parte + excepción.
  - `tests/csp_redirect.rs` (11): acumulación CSP, sólo Document/Subdocument,
    excepciones concretas y totales, `$csp` sin valor → unsupported,
    `redirect`/`$empty`, `redirect-rule` solo y con bloqueo, prioridad de
    token, excepción que anula bloqueo+redirect, `$important`, bloqueo
    dinámico que habilita `redirect-rule`, `@@...$redirect` → unsupported.
  - `tests/removeparam.rs` (11): borrado literal case-insensitive, `None` quita
    todo, excepciones, regex sobre nombre decodificado (`%75tm`, `+`), orden y
    duplicados, URL sin cambios exacta, URL sin query/vacía, separadores
    vacíos, `regex_is_valid`, reglas del motor, `~foo` unsupported, regex
    inválida, regex con `$` ancla y coma, `$domain=`/patrón.
  - `tests/cosmetic.rs` (14): dominios/subdominios/negativos, sólo negativos,
    detección procedural (`:has(` nativo no), CSS con dedupe y llaves
    ignoradas, excepciones de selector (genéricas/específicas/subdominio),
    procedural y `+js` exceptions, `$generichide`, `$specifichide`,
    `$elemhide` (vacío total), flags con `$domain=`, `$document`, filtros HTML
    (`specific`), escapado de `</script>` en el runtime, URL inválida.
  - `tests/scriptlets.rs` (12): parseo nombre/args/raw, `.js` final, escapes
    `\,` y `\\`, desconocidos, alias vía `kuruf-resources`, específicos vs
    genéricos, excepciones canónicas (`set` == `set-constant`) y por args,
    literales desconocidos, dedupe, `+js` malformados, escape `</script>`,
    flags `$generichide`/`$specifichide`.
  - `tests/dynamic.rs` (14): mapeo `DynamicType`, `Display`/`FromStr`,
    errores, `set/get/remove/rules/len/is_empty`, `parse_rules`, subdominios y
    comodines, precedencia por especificidad, Allow dinámico (anula bloqueo,
    limpia CSP/removeparam), Block dinámico (sin filtros estáticos y sobre
    excepciones), Noop, `trusted_site` sobre dinámico,
    `set_dynamic_rules_text` (reemplaza todo y reporta errores), estrés
    multihilo con `Arc<FilterEngine>` (`assert_send_sync`).
  - `tests/load.rs` (1): 10.000 filtros sintéticos (8.000 bloqueos
    third-party, 500 excepciones, 300 con `$domain=`, 1.000 cosméticos
    genéricos, 200 específicos) + ~120 consultas de red y cosmética.
    Medición en debug: carga ~123 ms, consultas ~9 ms, total ~130 ms
    (umbral del test: < 2 s).
  - `tests/robustness.rs` (7): URLs raras y Unicode, listas basura generadas
    con LCG (25 rondas), filtros patológicos (50k chars, 1000 `^`, regex
    larga), lista grande con comentarios, recarga/borrado repetido, formas
    serde (kebab-case y roundtrip de `NetworkDecision`, `DynamicRule`,
    `CosmeticResult`, `ListStats`), estrés concurrente consultas + escrituras
    dinámicas.
  - `tests/cosmetic_runtime.rs` (1): ejecuta el runtime procedural generado
    en Node con un DOM simulado y comprueba `:has-text`, `:contains`,
    `:min-text-length`, `:upward(2)`, `:matches-attr`, `:xpath`,
    `:matches-css`, `:style`, `:remove`, combinador `>` y `MutationObserver`.
- Comprobación extra manual: la lista `crates/kuruf-lists/assets/kuruf-internal.txt`
  parsea con 96 filtros de red + 9 cosméticos, 0 `unsupported`/`errors`/
  `badfilters`, y bloquea `google-analytics.com` sólo como third-party.
- `cargo doc --no-deps -p kuruf-resources -p kuruf-adblock`: sin warnings.

## 4. Notas para el integrador

- `cargo check -p kuruf-engine --tests` compila con esta API.
- Ejecutando `cargo test -p kuruf-engine` (solo lectura, no se tocó ese crate)
  fallan 2 tests por expectativas del propio test, no por estos crates:
  1. `page_injection_has_css_and_js` espera `inj.css` con `.ad-box` para la
     página `https://news.example/story`, pero la regla de demo es
     `example.com##.ad-box` (no coincide con `news.example`).
  2. `redirect_and_dynamic_rules` usa la regla dinámica
     `blocked.test * * block` y espera bloquear `https://cdn.blocked.test/x.css`
     desde `https://news.example/`; en el formato `from to type action`,
     `from` es el origen (`news.example`) y `to` el destino
     (`cdn.blocked.test`), así que la regla correcta sería
     `* blocked.test * block`.
- `kuruf-adblock` no depende de `kuruf-lists`; la validación de la lista
  interna se hizo con una prueba temporal (eliminada) y queda como nota.

## 5. Limitaciones conocidas

- **IDN**: los dominios Unicode en filtros no se convierten a punycode; URLs
  con host IDN llegan como `xn--...` desde `url::Url`, por lo que una regla en
  Unicode no casaría. Los filtros en punycode funcionan.
- **Case-folding**: comparaciones de patrón y nombres de parámetros usan
  plegado ASCII (y `to_lowercase` Unicode en `removeparam`); no hay plegado
  Unicode completo en patrones de red.
- **Sintaxis no soportada** (por contrato): `$cookie`, `$header`, `$popup`,
  `$method=`, `$to=`, `$replace`, `$removeheader`, `$permissions`,
  `$uritransform`, `$inline-script`, negaciones de tipo (`~script`),
  `#$#`/`#%#`, `#@?#`, excepciones con `$redirect`/`$redirect-rule`. Las
  regex con lookaround/backreferences no compilan con el crate `regex`
  (cuentan como `errors`).
- **Runtime procedural**: cubre los operadores del contrato y casos con
  combinadores simples; `:watch-attr` y `:others` degradan a no-op; no observa
  cambios de atributos (sólo `childList`/`characterData`/subtree) para evitar
  bucles con el propio ocultado; `:remove()` y `:style()` actúan directamente
  y no ocultan con `display:none`; no implementa `:matches-path` con hash ni
  selectores procedurales anidados dentro de `:has(...)` nativo; XPath se
  evalúa sobre `document`, no sobre el nodo previo.
- **Scriptlets**: no se implementan tokens extra de uBO como
  `noopPromiseReject`/`trueFunc`/`falseFunc` (sí los del contrato y
  `noopStr`/`emptyStr`/`trueFunc`/`falseFunc` en `set-constant`), ni el modo
  "retry" de uBO para propiedades no configurables; `aopr`/`aopw`/
  `set-constant` instalan accesos diferidos en eslabones intermedios
  inexistentes, pero si una propiedad existente es no configurable y falla
  también en el prototipo se ignoran sin romper la página.
- **`prevent-xhr`**: simula la respuesta en instancias concretas sombreando
  propiedades/métodos propios; no replica todos los estados/eventos de un XHR
  real (p. ej. `progress`, `timeout`, `withCredentials`), y si el entorno no
  tiene `Event`/`dispatchEvent` cae a invocar sólo `on*`.
- **`json-prune`**: `requiredProps` con `-`/`[]` (comodines de array) no se
  evalúan como requisito; sólo rutas con índices numéricos o propiedades.
- **Cookies**: `remove-cookie` sólo puede caducar cookies no `HttpOnly` (límite
  del navegador) y prueba combinaciones de path/domain del host actual.
- **Cosmética**: los filtros HTML con selector vacío o `#@#^...` no existen
  como sintaxis; `#@#` no elimina entradas de `html_filters` (sólo selectores
  planos/procedurales y scriptlets, según contrato).
- **Rendimiento**: la reconstrucción de índices tras `add_filter_list` es
  O(filtros × 4-gramas) para calcular frecuencias; con listas muy grandes y
  muchas llamadas incrementales puede ser conveniente añadir todas las listas
  y llamar a `finalize()` una vez (el resultado es el mismo).
