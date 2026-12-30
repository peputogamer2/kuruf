# Overlay de marca y ligereza de Kürüf (`chromium/overlay/`)

Este directorio contiene la capa de marca, empaquetado y configuración de Kürüf
que acompaña al fork de Chromium 159.0.8154.112 + ungoogled-chromium
159.0.8154.112-1. **No contiene parches C++ propios**: en esta ola no se ha
inventado ningún cambio de código que no se haya podido compilar y verificar
contra el árbol real de Chromium.

## Contenido

| Ruta | Qué es | ¿Lo consume el build hoy? |
|---|---|---|
| `BRANDING` | Plantilla de marca en el formato `BRANDING` de Chromium (ASCII: `Kuruf`). | No. Es una plantilla para la fase de integración de marca (ver abajo). |
| `icons/kuruf.svg` | Icono vectorial principal (escudo teal + K ámbar). | No (se usa en empaquetado cuando exista el instalador). |
| `icons/kuruf-symbolic.svg` | Variante monocroma (`currentColor`) para bandejas/temas. | No. |
| `icons/kuruf-{16,32,48,128,256}.png` | Iconos PNG RGBA deterministas. | No. |
| `icons/README.md` | Origen y regeneración de los iconos. | — |
| `tools/generate-icons.py` | Generador sin dependencias (Python 3 stdlib). | Se ejecuta a mano; no durante el build. |
| `kuruf.desktop` | Lanzador Linux (`Exec=kuruf %U`, `Icon=kuruf`, acciones ventana nueva/incógnito). | No: plantilla para el futuro paquete `.deb`/`.rpm`/tarball. |
| `policies/policies.json` | Políticas recomendadas (proxy local, extensión forzada, telemetría off, etc.). | No automáticamente: se instala en `/etc/chromium/policies/managed/` o por el instalador. |
| `policies/policies-legacy-proxy.json` | Variante con `ProxyMode`/`ProxyServer`/`ProxyBypassList` (deprecados en 159). | No. |
| `policies/policies-windows.reg.template` | Plantilla de registro para `HKLM\SOFTWARE\Policies\Chromium`. | No: importación manual/administrador. |
| `policies/README.md` | Detalle de cada política, rutas y matices. | — |
| `THIRD_PARTY_NOTICES.md` | Créditos y licencias (ungoogled-chromium BSD-3-Clause, Chromium BSD-3-Clause). | — |

Los archivos compilables de configuración están **fuera** de este directorio, en
`chromium/args.gn` (+ `chromium/args.linux.gn`) y en el vendor
`chromium/upstream/ungoogled-chromium/`.

## Qué sobrescribe a Chromium (y qué no)

- **Hoy (esta ola):**
  - `chromium/args.gn` (+ `chromium/args.linux.gn` en Linux) es lo único que
    altera el build: define flags GN verificados (des-Googlificación, sin PGO,
    sin símbolos, ThinLTO, extensiones completas, sin print preview, sin
    Widevine/SwiftShader, etc.).
  - `chromium/upstream/ungoogled-chromium/patches/` (107 parches) +
    `utils/prune_binaries.py` + `utils/domain_substitution.py` se aplican al árbol
    de Chromium siguiendo el flujo oficial de ungoogled-chromium.
  - El overlay (`BRANDING`, iconos, `.desktop`, políticas) **no** se copia dentro
    de `src/`: `scripts/build-chromium.*` lo copia a `out/kuruf/overlay/` para
    empaquetado/instalación. Ningún archivo de Chromium es sobrescrito por el
    overlay en esta ola.
- **Fase siguiente (no hecha ni verificada):** integrar la marca en el árbol de
  fuentes. Chromium 159 permite redirigir la marca con args GN reales
  (`build/config/chrome_build.gni:94-111`):
  `branding_path_component = "kuruf"`, `branding_path_product = "kuruf"`,
  `branding_file_path = "//chrome/app/theme/kuruf/BRANDING"`. Para que el build
  funcione habría que colocar en `chrome/app/theme/kuruf/` el `BRANDING` y
  **todos** los recursos que Chromium espera (logos `product_logo_*.png`,
  iconos `.ico`/`.icns`, recursos de instalador, etc.), y compilar para
  comprobar que no falta ninguno. No se activa en `args.gn` precisamente porque
  no se ha podido validar con una compilación real.

## Cómo se conecta con el resto de Kürüf

1. **Escudo (hoy, fase 1):** el motor Rust (`kuruf-engine` + `kuruf-proxy`,
   agente E) escucha en `127.0.0.1:8787` como proxy MITM local. El navegador se
   lanza apuntando a él:

   ```sh
   chrome --proxy-server=http://127.0.0.1:8787 \
          --proxy-bypass-list="localhost;127.0.0.1;[::1]" \
          --user-data-dir="$HOME/.local/share/kuruf/profile"
   ```

   (en Linux, `--proxy-bypass-list` usa `;` como separador; en Windows también
   `;`). La vía persistente es `policies/policies.json` (`ProxySettings`). El
   proxy inyecta cosmética/scriptlets y aplica privacidad/bloqueo. Limitación
   conocida: solo cubre lo que pasa por HTTP/HTTPS vía proxy; WebRTC/UDP y
   conexiones directas de otros procesos no pasan por él (la política
   `WebRtcIPHandling` mitiga la fuga UDP).
2. **Integración FFI (futura, fase 2):** `kuruf-ffi` expondrá el escudo al
   proceso del navegador para bloquear en red sin proxy MITM. Requerirá parches
   C++ propios en Chromium (p. ej. en `net::URLRequest`/`NetworkService` o en la
   capa de red), que deberán verificarse con `git apply --check` contra el tag
   159.0.8154.112 y compilarse antes de entrar al repo. **Hoy no existe ninguno.**
3. **UI propia en Rust (futura, fase 3):** `kuruf-ui` (egui) sustituirá la UI
   de Chromium (barra de direcciones, pestañas, panel del escudo). Fase 1 de UI:
   overlay visual sobre la UI de Chromium (branding + recursos); fase 2:
   integrar la UI Rust en el proceso del navegador vía `kuruf-ffi` (ventana
   nativa + web contents embebidos). Nada de esto está implementado en esta ola.

## Verificación

```powershell
python scripts/verify-fork.py          # o: powershell -NoProfile -File scripts/verify-fork.ps1
```

Comprueba, entre otras cosas: SHA-256 del vendor, `series`, existencia y
sintaxis básica de `args.gn`, presencia de iconos/`.desktop`/`BRANDING`,
validez JSON de las políticas y coherencia de las claves de política usadas.
Lo que **no** puede verificar: que el build de Chromium complete, el tamaño
final del binario o el comportamiento en tiempo de ejecución (no hay
Visual Studio/depot_tools/árbol completo aquí).
