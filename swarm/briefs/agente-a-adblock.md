# Agente A — `kuruf-resources` + `kuruf-adblock`

Eres el dueño del corazón del escudo de Kürüf: el motor de bloqueo compatible con
uBlock Origin y la biblioteca de scriptlets/recursos neutered. Lee primero
`docs/CONTRACTS.md` (secciones 1 y 2) y `swarm/README.md`.

## Archivos que posees

- `crates/kuruf-resources/**`
- `crates/kuruf-adblock/**`
- `swarm/reports/agente-a-adblock.md`

No edites nada más (salvo añadir dependencias en los `Cargo.toml` de esos dos crates).

## Entregables

### 1. `kuruf-resources`

- Scriptlets JS propios (sin copiar código de uBO), 17 scriptlets del contrato, con
  alias, `scriptlets()`, `has_scriptlet()`, `canonical_scriptlet()`, `scriptlet_js()`.
  - Cada scriptlet se genera como IIFE con try/catch y argumentos serializados con
    `serde_json` o escapado JS equivalente (evita inyección con comillas/backslashes).
  - Implementaciones robustas y fieles a la semántica de uBO:
    - `abort-on-property-read(chain)`: `Object.defineProperty` en el padre con getter que
      lanza `ReferenceError`; soporta cadenas con `window.`/`document.`/`this.`, si el
      padre no existe espera/observa o usa Proxy? Lo mínimo sólido: resolver
      `window`/`document`/objetos existentes; si la propiedad padre aún no existe,
      definirla como objeto? Cuidado con romper sitios. Implementación tipo uBO: define
      la propiedad en el objeto padre; si el padre no existe, no falla.
    - `abort-on-property-write(chain)`: setter que lanza `ReferenceError`.
    - `abort-current-script(chain, needle)`: engancha el getter/setter de la propiedad
      (p. ej. `document.currentScript` o `window.foo`) y lanza `ReferenceError` cuando el
      script actual contiene `needle` (regex o subcadena); si no hay needle, siempre.
    - `set-constant(chain, value, mode?)`: valores `true/false/null/undefined/emptyArr/
      emptyObj/noopFunc/noopPromise` o literal; `mode` opcional `asFunction` (devuelve
      función que retorna el valor) o `asCallback` (envuelve callback). Define la
      propiedad con getter no configurable? (uBO usa configurable false y re-define si
      existe).
    - `prevent-setTimeout(needle?, delay?)`, `prevent-setInterval(needle?, delay?)`:
      envuelven el nativo; si el callback (o el delay si es numérico y coincide) contiene
      needle (regex o substring) lo anulan y devuelven un id inerte. Sin args, anulan todo?
      uBO con sin args no hace nada; con `needle` vacío / `*`... documenta y acepta: sin
      args = no-op (no romper la página).
    - `prevent-fetch(needle?, responseBody?)`: si la URL (o `needle` regex/substring)
      coincide, devuelve una `Response` falsa (status 200, cuerpo `responseBody` o vacío)
      como promesa resuelta; si no, llama al fetch original. También parchea
      `Response.prototype.json/text`? No hace falta.
    - `prevent-xhr(needle?, responseText?)`: envuelve `XMLHttpRequest`; para URLs que
      coinciden, intercepta `open`/`send` y simula una respuesta vacía/`responseText` con
      `readyState=4`, `status=200`, disparando `onreadystatechange`/`onload`.
    - `json-prune(propsToRemove, requiredProps?)`: envuelve `JSON.parse` y
      `Response.prototype.json`: elimina propiedades de las rutas indicadas (soporta
      espacio y `-` para arrays? mínimo: rutas separadas por espacio con notación de
      puntos) si se cumplen `requiredProps` (si se dan).
    - `remove-cookie(needle?)`: borra `document.cookie` (todas o las que coinciden con
      regex `needle`) expirándolas con `expires=Thu, 01 Jan 1970...` en `document.cookie`.
    - `set-cookie(cookie)`: escribe `document.cookie = cookie` periódicamente? Una vez y
      en `document-start` suele bastar; documenta.
    - `noeval`: `window.eval = () => undefined` (y `Function`? no, solo eval; `silent-noeval` alias).
    - `nowebrtc`: anula `RTCPeerConnection`/webkit/moz.
    - `prevent-addEventListener(type, pattern)`: intercepta `EventTarget.prototype.addEventListener`;
      si `type` coincide (o `*`/vacío) y `listener.toString()` coincide con `pattern`
      (regex/subcadena) no lo registra.
    - `remove-node-text(nodeName, text)`: elimina nodos de texto que coinciden (útil en
      document-start con MutationObserver).
    - `disable-newtab-links`: `target="_blank"`/`window.open`? uBO desactiva enlaces
      `target=_blank`: intercepta clicks en `a[target=_blank]` y evita abrir pestaña?
      Implementación simple: `window.open = () => null` y quita `target=_blank` vía
      listener de click en captura con preventDefault + location.assign. Documenta.
    - `prevent-window-open(pattern?, delay?)`: si la URL contiene pattern (regex/substring)
      o sin pattern siempre, devuelve null sin abrir.
  - Los scriptlets que reciben `needle`/`pattern` deben aceptar `/regex/flags` o
    subcadena literal (case-insensitive para substring, como uBO).
  - Tests: existencias/alias, que `scriptlet_js` devuelve None para desconocidos, que el
    JS generado no contiene `</script>` literal problemático, que es sintácticamente
    válido (puedes invocar `node --check` en tests solo si `node` está disponible:
    `Command::new("node")`; si no, saltar el test sin fallar — pero escribe un test que
    pase siempre con comprobaciones básicas). Durante el desarrollo valida TODO el JS con
    `node --check` (el agente debe hacerlo manualmente).
- Recursos neutered: `noopjs`, `noop.txt`, `noop.html`, `noop.css`, `noop.json`,
  `noop.xml`, `noop.gif` (GIF89a 1x1 transparente válido), `noop.png` (PNG 1x1 válido),
  `noop.svg`, `noop-vast2.xml` (VAST 2.0 mínimo válido), `noop-vmap1.0.xml` (VMAP 1.0
  mínimo válido), alias y fallback por extensión según contrato.
- Comentarios/cabeceras SPDX en cada archivo.

### 2. `kuruf-adblock`

Implementación completa del contrato (sección 2 de `docs/CONTRACTS.md`): parser de
listas, motor de red indexado, cosmética + runtime procedural JS, scriptlets vía
`kuruf-resources`, HTML filters, matriz dinámica, estadísticas.

Sugerencias de estructura (puedes cambiarla):
`src/lib.rs` (API pública), `src/network.rs`, `src/parser.rs`/`src/options.rs`,
`src/pattern.rs`, `src/cosmetic.rs`, `src/cosmetic_runtime.js`, `src/dynamic.rs`,
`src/removeparam.rs`, `src/stats.rs`, tests en `tests/`.

Puntos críticos:

- **Precisión**: sigue la semántica del contrato al pie de la letra (prioridades
  important/excepciones, `$badfilter`, `$domain` con `~`, `denyallow`, third-party con
  `psl`, `$redirect`/`redirect-rule`, `$csp` y sus excepciones, `$removeparam` y
  `apply_remove_params`, flags de excepciones cosméticas, `$document` = trusted).
- **Rendimiento**: índice por tokens para filtros de red; `check_network` no debe
  recorrer todos los filtros. Incluye un test de carga con ≥10.000 filtros sintéticos + unas
  decenas de peticiones, sin `#[ignore]`, que corra en menos de ~2 s en debug (o usa
  `--release` mentalmente: sé conservador). Evita recompilar regex en cada consulta.
- **Robustez**: ningún pánico con filtros malformados, regex inválidas, URLs raras,
  listas gigantes o vacías. `check_network` sobre URL inválida no debe explotar
  (decide: sin coincidencias salvo patrones triviales).
- **Concurrencia**: `FilterEngine: Send + Sync`; la matriz dinámica con `RwLock`.
  `add_filter_list`/`remove_filter_list` dejan el motor listo para consultar sin
  `finalize()` (puedes reconstruir índices ahí; `finalize()` idempotente).
- **`cosmetic_for`**: genera `css` y `js` listos. Runtime procedural JS propio que
  aplique `:has-text`, `:contains`, `:upward`, `:xpath`, `:matches-css`,
  `:matches-attr`, `:min-text-length` con `MutationObserver` y degradación segura.
  Los scriptlets se resuelven con `kuruf_resources::scriptlet_js`; desconocidos a
  `unknown_scriptlets`.
- **Tests**: amplios, en `tests/` por área (red, opciones, cosmética, scriptlets,
  dinámico, removeparam, csp/redirect, carga, robustez). Casos estilo EasyList/uBO
  reales (inventa fragmentos representativos: `||ads.example.com^$third-party`,
  `@@||example.com/ok.js$script`, `example.com##.ad`, `example.com#@#.ad`,
  `##+js(set-constant, foo.bar, true)`, etc.).

## Flujo de trabajo

1. Implementa `kuruf-resources` y pruébalo (`cargo test -p kuruf-resources`).
2. Implementa `kuruf-adblock` incrementalmente: parser+tipos → red → cosmética →
   dinámico → runtime JS → tests de carga/robustez.
3. Ejecuta `cargo test -p kuruf-resources -p kuruf-adblock` hasta que todo pase en verde.
4. Escribe `swarm/reports/agente-a-adblock.md` y responde con resumen (archivos, tests,
   decisiones, limitaciones).

Presupuesto: prioriza corrección y cobertura del contrato sobre florituras. Si algo del
contrato es ambiguo, elige la opción más fiel a uBlock Origin y documéntalo.
