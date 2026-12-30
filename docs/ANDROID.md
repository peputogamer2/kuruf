# Kürüf Android — todo Rust + Android System WebView

> **Estado**: diseñado, **pendiente de implementar** (siguiente fase). Este documento
> fija la arquitectura para que la app móvil comparta marca, diseño y escudo con el
> Kürüf de escritorio sin compilar Chromium ni Gecko.

## Idea

En Android **no hace falta compilar Chromium**: todos los teléfonos traen
**Android System WebView** (Chromium ya compilado y actualizado por el sistema). La app
Kürüf:

- Pinta **toda la interfaz en Rust** con **egui** (reutilizando tema, colores, widgets y
  textos de `kuruf-ui`: pestañas compactas, omnibox en píldora, panel del escudo,
  ajustes, historial, «Acerca de Kürüf»).
- Usa el **WebView del sistema** como motor, creado y colocado desde Rust vía **JNI**,
  como vista nativa en el hueco entre las barras dibujadas por egui.
- Aplica el **escudo Kürüf** (`kuruf-engine`) directamente por JNI, sin portero MITM:
  - `shouldInterceptRequest` → `Shield::check` para bloquear peticiones y servir
    `$redirect` (noop) o respuestas 204.
  - `WebViewCompat.addDocumentStartJavaScript` (AndroidX WebKit) → inyecta el CSS
    cosmético y el JS de página (`Shield::page_injection`: hardening + procedurales +
    scriptlets).
  - Historial, ajustes y listas se leen/escriben del mismo formato que en escritorio
    (`kuruf-config`, `kuruf-lists`).

**Código propio 100 % Rust**: no hay app Kotlin/Compose. Solo se invoca por JNI la
clase Java del sistema `android.webkit.WebView` (inevitable: es una vista de Android).

## Componentes

```
android/
├── app/                 # proyecto Gradle mínimo (empaqueta el .so y los assets)
├── rust/                # crate cdylib `kuruf-android` (JNI):
│                        #   - kuruf-engine, kuruf-config, kuruf-lists embebidos
│                        #   - glue JNI para WebView (crear vista, cargar URL,
│                        #     shouldInterceptRequest, addDocumentStartJavaScript)
│                        #   - AndroidApp (android-activity + winit + egui + glow)
│                        #   - pantallas: pestañas, omnibox (DuckDuckGo), escudo,
│                        #     ajustes, historial, «Acerca de Kürüf»
└── README.md
```

- **UI**: `egui` + `winit` + `android-activity` (soporte Android de winit) + `glow`.
  Se extrae el tema/widgets de `kuruf-ui` a código reutilizable (o se comparte crate
  `kuruf-ui-core`).
- **WebView**: instanciado con `jni` (`FindClass("android/webkit/WebView")`,
  constructor con `JNIEnv`/contexto de la actividad; `addView` al `content` con
  márgenes para dejar libres las barras de egui). Entrada táctil: la zona del WebView
  la gestiona el propio WebView; las barras/paneles, egui.
- **Escudo**: nueva capa JNI `kuruf-ffi`/`kuruf-android` que expone `check` y
  `page_injection` a la capa Java del WebView (o se implementa `WebViewClient` con
  `shouldInterceptRequest` desde Java mínimo generado por JNI; el motor y la lógica
  viven en Rust).
- **Privacidad**: JS de hardening (GPC, WebRTC opcional) inyectado al inicio; limpieza
  de parámetros de rastreo al cargar URLs; búsqueda DuckDuckGo; sin telemetría.

## Requisitos de compilación

| Herramienta | Uso |
|---|---|
| Android SDK (platform 35+, build-tools) | Gradle/APK |
| Android NDK | enlazador/cabeceras para las librerías nativas |
| Rust targets: `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android` | `.so` del motor/UI |
| `cargo-ndk` | compilar el cdylib para Android |
| Gradle + JDK 17/21 | empaquetar el APK |

Alternativa recomendada: compilar el APK en **GitHub Actions** (`ubuntu-latest` trae
SDK/NDK) → artefacto gratis, sin instalar nada localmente.

## Distribución (gratis)

- **GitHub Releases**: APK firmado (debug/release) + código.
- **F-Droid**: la app es software libre GPL-3.0 y sin dependencias propietarias.
- **Google Play** (opcional, 25 USD único): no necesario para empezar.

## Límites honestos

- **Extensiones de Chrome**: WebView no carga extensiones. El escudo Kürüf sí funciona
  porque es nativo. (Si algún día se quisiera extensiones en Android, habría que usar
  GeckoView de Firefox para Android o un fork tipo Cromite.)
- La versión de WebView depende del dispositivo (en Android moderno se actualiza por
  Play Store; en algunas ROMs puede ir atrasada).
- La privacidad a nivel de cabeceras es parcial (WebView no permite reescribir todas
  como el portero de escritorio); sí se bloquea, redirige, limpia URLs e inyecta JS.
- El renderizado de las páginas lo hace WebView (no egui): egui dibuja el marco y los
  paneles, y el WebView ocupa el área central.

## Pasos de implementación (siguiente fase)

1. `crates/kuruf-android` (cdylib JNI) con `Shield` + `shouldInterceptRequest` +
   inyección al inicio; tests Rust de las funciones JNI (sin emulador).
2. App `android-activity` + `egui` mínima (ventana con botón) compilando APK en CI.
3. Integrar WebView (JNI) y navegación: pestañas, omnibox DuckDuckGo, atrás/adelante.
4. Pantallas del escudo (contadores, sitio de confianza, listas), ajustes e historial;
   «Acerca de Kürüf» con la misma marca.
5. APK release firmado + workflow de GitHub Actions + ficha F-Droid.
