# gecko/ — capa de interfaz y marca Kürüf para LibreWolf/Firefox

Archivos que el Kit (`scripts/kuruf-gecko.ps1` en Windows, `scripts/kuruf-gecko.sh`
en Linux) copia/fusiona en el perfil y la instalación de **LibreWolf** (motor
Firefox/Gecko precompilado). No requieren compilar nada.

```
gecko/
├── chrome/
│   ├── userChrome.css    # Tema de la ventana del navegador (pestañas compactas,
│   │                     # omnibox en píldora, paleta noche + celeste Kürüf)
│   └── userContent.css   # Nueva pestaña: marca Kürüf, buscador y tiles redondeados
├── home/
│   └── index.html        # Página de inicio local: buscador DuckDuckGo, accesos,
│                         # tarjeta de estadísticas (GET /__kuruf/stats) y «Acerca de Kürüf»
├── user.js               # Preferencias del perfil (privacidad, búsqueda, UI, sin cuentas)
└── README.md
```

## Cómo se aplica

El Kit fusiona en `LibreWolf/distribution/policies.json` (respaldando el original):

- `Proxy`: `fixed_servers` → `http://127.0.0.1:8787` (el portero de Kürüf).
- `Preferences`: `toolkit.legacyUserProfileCustomizations.stylesheets=true`,
  `security.enterprise_roots.enabled=true`, homepage local, sin sugerencias de búsqueda,
  sin patrocinados, sin cuentas Firefox, GPC activado…
- `Homepage`: página de inicio local `file:///…/gecko/home/index.html`.
- `SearchEngines`: DuckDuckGo por defecto; quita Google y Bing.
- `FirefoxHome.TopSites = true` (sin patrocinados) para los accesos tipo Brave.
- Conserva íntegras las políticas de privacidad de LibreWolf.

## Editar la UI

- Cambia los CSS/HTML aquí y vuelve a ejecutar el Kit (o copia los archivos al perfil).
- No hace falta recompilar Gecko ni Chromium.
- La UI propia en Rust (panel del escudo, ajustes, historial, «Acerca de») vive en
  `crates/kuruf-ui`; se recompila solo con `cargo build -p kuruf-ui`.

## Créditos y licencias

- `gecko/` es obra de Kürüf bajo GPL-3.0-or-later.
- LibreWolf/Firefox son proyectos independientes (MPL-2.0); Kürüf no está afiliado a
  Mozilla ni a LibreWolf.
- La página de inicio no carga recursos externos (solo enlaces y un `fetch` opcional a
  `http://127.0.0.1:8787/__kuruf/stats`, loopback).
