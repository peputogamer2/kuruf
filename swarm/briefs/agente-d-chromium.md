# Agente D — Fork de Chromium (capa de des-Googlificación + ligereza + build)

Eres el dueño de la capa que convierte Chromium en **Kürüf**: un fork des-Googlificado,
sin telemetría, **más ligero que Chromium original** y reproducible. Lee primero
`swarm/README.md` y `docs/CONTRACTS.md` (visión general). No toques crates Rust.

## Contexto

- Kürüf = fork de Chromium (C++: Blink, V8, red, **extensiones completas**) + núcleo
  Rust propio (`kuruf-*`: escudo uBO-like, privacidad, proxy, UI egui) + upstream de
  patches de-Googling de **ungoogled-chromium** (BSD-3-Clause) que se acredita en NOTICE.
- Versión fijada: **Chromium 159.0.8154.112**; ungoogled-chromium tag
  **`159.0.8154.112-1`** (publicado 2026-12-17; `chromium_version.txt` = 159.0.8154.112).
- NO se puede compilar Chromium aquí (no hay Visual Studio/depot_tools y llevaría horas
  y >100 GB). El entregable es la **capa de fork reproducible y verificada offline**:
  patches vendorizados, args GN, overlay de marca, scripts de build y documentación.
- Objetivo de ligereza: el binario y el consumo deben quedar **por debajo** de Chromium
  original: además de lo que ya quita ungoogled (Safe Browsing, sync, telemetría,
  updater, etc.), desactivar/podar todo lo innecesario (ver abajo).

## Archivos que posees

- `chromium/**`
- `scripts/**` (solo scripts relacionados con Chromium/build; no pises scripts de otros)
- `swarm/reports/agente-d-chromium.md`

## Entregables

1. **Vendorizar ungoogled-chromium `159.0.8154.112-1`** en
   `chromium/upstream/ungoogled-chromium/`:
   - Descarga el tarball del tag: `https://github.com/ungoogled-software/ungoogled-chromium/archive/refs/tags/159.0.8154.112-1.tar.gz`
     (o `codeload.github.com/...`), extráelo y copia lo necesario: `patches/` (con
     `series` y todos los `.patch`), `utils/` (scripts Python: `patches.py`,
     `domain_substitution.py`, `prune_binaries.py`, `downloads.py`, `_common.py`,
     `clone.py`, `filescfg.py`, `make_domsub_script.py`, `_extraction.py`, etc., sin
     tests si pesan poco; mejor completos), `flags.gn`, `pruning.list`,
     `domain_substitution.list`, `domain_regex.list`, `downloads.ini`,
     `chromium_version.txt`, `revision.txt`, `LICENSE` (BSD-3-Clause) y `README.md`.
   - **Verifica integridad offline**: escribe
     `chromium/upstream/ungoogled-chromium/SHA256SUMS` (sha256 de cada archivo
     vendorizado o del tarball) y un test/script de comprobación
     `scripts/check-chromium-vendor.py` (o `.ps1`) que valide checksums y que cada
     patch listado en `patches/series` existe. Ejecútalo y deja evidencia.
   - Anota tamaños (nº de patches, KB totales).
2. **`chromium/args.gn`** de Kürüf (comentado, en español/inglés claro): parte de
   `flags.gn` de ungoogled + decisiones propias:
   - Rendimiento/ligereza: `is_official_build = true` (o modo release), `is_debug = false`,
     `symbol_level = 0`, `blink_symbol_level = 0`, `v8_symbol_level = 0`,
     `enable_nacl = false`, `enable_widevine = false`, `enable_remoting = false`,
     `enable_print_preview = false` (si se puede), `enable_basic_printing = false`?
     (valorar; coméntalo), `use_thin_lto = true` (o comenta la alternativa), sin PGO
     de Google (`chrome_pgo_phase = 0`), `use_official_google_api_keys = false`,
     `google_api_key = ""`, `google_default_client_id = ""`,
     `google_default_client_secret = ""`, `enable_google_now = false`,
     `disable_fieldtrial_testing_config = true`, sin crash reporter, sin breakpad,
     `enable_background_mode = false`, sin updater (`enable_component_updater`?
     comprobar nombres reales), `enable_extensions = true` (¡extensiones completas!),
     `enable_webui = true`? (solo si aplica/está verificado), `use_qt = false`,
     `enable_mus = false`? etc.
   - IMPORTANTE: no inventes flags GN a ciegas. Verifica los nombres de los flags
     contra el código de Chromium 159 cuando puedas: descarga archivos concretos vía
     `https://chromium.googlesource.com/chromium/src/+/refs/tags/159.0.8154.112/<path>?format=TEXT`
     (base64) o `+archive/refs/tags/159.0.8154.112/<dir>.tar.gz`. Si no puedes
     verificar un flag, no lo pongas (o déjalo comentado con nota). Incluye en el
     reporte qué flags verificaste y cuáles no.
   - Deja claro en comentarios qué es de ungoogled (`flags.gn`) y qué añade Kürüf.
   - Opcional pero valioso: argumentos para Windows y Linux (secciones comentadas).
3. **Overlay de marca y ligereza** en `chromium/overlay/`:
   - Recursos de marca Kürüf: `BRANDING`/README, iconos SVG/PNG simples (si puedes
     generarlos con código/script; no hace falta binarios grandes), plantilla `.desktop`
     para Linux (`kuruf.desktop`), `policies.json` de ejemplo con extensiones forzadas
     para el proxy local (`ProxyMode: fixed_servers`, `ProxyServer: http://127.0.0.1:8787`,
     `ProxyBypassList` para localhost, `ExtensionInstallForcelist`/`ExtensionSettings`
     para una futura extensión de compañía, `MetricsReportingEnabled: false`,
     `SafeBrowsingProtectionLevel`? deshabilitado, etc. — usa nombres reales de
     políticas de Chromium/Crashpad; verifica o documenta).
   - `chromium/overlay/README.md` explicando qué archivos sobrescriben a Chromium y qué
     queda para fases siguientes (UI Rust, integración FFI). No inventes parches C++
     que no puedas verificar; si añades algún parche propio, debe aplicar con
     `git apply --check` contra los archivos reales de Chromium 159 (descargados de
     googlesource) — si no puedes verificarlo, no lo incluyas y descríbelo como
     roadmap en `docs/CHROMIUM_FORK.md`.
4. **Orquestador de build** en `scripts/`:
   - `scripts/build-chromium.ps1` (Windows) y `scripts/build-chromium.sh` (Linux/macOS),
     con parámetros (directorio de trabajo, `--fetch`, `--apply`, `--build`,
     `--target`, o flags equivalentes), que sigan el flujo documentado de
     ungoogled-chromium: obtener depot_tools + `fetch --nohooks chromium` (o
     `gclient`), checkout del tag `159.0.8154.112`, `gclient sync`/hooks, aplicar
     `prune_binaries.py`, `patches.py apply`, `domain_substitution.py apply`, copiar
     overlay de Kürüf + `args.gn`, `gn gen out/kuruf` y `autoninja -C out/kuruf chrome`
     (u objetivo equivalente). Incluye comprobaciones de requisitos y mensajes claros.
     No es necesario ejecutarlos hasta el final (no hay Chromium), pero sí validar su
     sintaxis (p. ej. `powershell -NoProfile -Command "& { [scriptblock]::Create((Get-Content -Raw scripts/build-chromium.ps1)) | Out-Null }"`).
   - `scripts/verify-fork.ps1` o `.py`: verificación offline (checksums + series +
     args.gn existe + overlay existe). Debe correr aquí y pasar.
5. **Documentación**: `docs/CHROMIUM_FORK.md` (en español):
   - Arquitectura del fork: Chromium upstream (tag) + ungoogled patches + Kürüf args +
     overlay + crates Rust (escudo vía proxy local MITM hoy, FFI `kuruf-ffi` en el
     futuro, UI egui `kuruf-ui`).
   - Qué se elimina (Google: Safe Browsing, sync, telemetría, updater, field trials,
     RLZ, GCM, crash reporting, AI, dominios Google...) y qué se desactiva/poda para
     ser más ligero (widevine, nacl, remoting, símbolos, locales extra, componentes,
     PGO de Google...). Lista concreta y honesta.
   - **Extensiones**: Chromium mantiene el subsistema completo de extensiones
     (`extensions` habilitado, Chrome Web Store fuera de Google por defecto — se
     instala desde archivo/zip o fuente propia); Kürüf no depende de WebExtensions para
     bloquear (el escudo es nativo en Rust), pero las extensiones del usuario siguen
     funcionando.
   - UI: el objetivo es UI propia en Rust (`kuruf-ui`, egui); fase 1 overlay sobre la
     UI de Chromium, fase 2 integración de la UI Rust en el proceso del navegador.
   - Pasos de compilación, requisitos (depot_tools, VS Build Tools en Windows, ~100 GB
     y 8–16 GB RAM), tiempos estimados, y verificación de que no hay llamadas de fondo.
   - Estado honesto: qué está verificado aquí y qué no se pudo compilar.
   - Créditos/licencias: ungoogled-chromium BSD-3-Clause (texto en su LICENSE y
     mención en NOTICE).
6. **`swarm/reports/agente-d-chromium.md`**: hecho, fuentes verificadas, tamaños,
   checksums, limitaciones.

## Flujo de trabajo sugerido

1. Descarga y examina el tarball de ungoogled (lee su `docs/building.md`, `flags.gn`,
   `patches/series`, `utils/*.py` para entender el flujo exacto).
2. Copia lo vendorizado, genera `SHA256SUMS`, escribe y ejecuta el verificador.
3. Investiga flags GN reales de Chromium 159 (googlesource) y escribe `args.gn`.
4. Escribe overlay, scripts de build, docs y reporte.
5. Verifica todo lo verificable offline y responde con resumen.

Sé riguroso con la honestidad técnica: nada de afirmar que algo compila si no se
verificó. En el reporte separa "verificado" de "no verificable en este entorno".
