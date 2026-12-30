# Compilar Kürüf para Windows desde GitHub Actions con Ubicloud

Esta guía explica cómo compilar el fork de Chromium de Kürüf (**Windows x64**) sin una
VM propia, usando el flujo **cruzado Linux → Windows** (`scripts/build-chromium-cross-win.sh`)
en un **runner gestionado de Ubicloud** lanzado desde **GitHub Actions** con el workflow
[`.github/workflows/build-windows-cross.yml`](../.github/workflows/build-windows-cross.yml).

> **Estado**: ver [Estado](#estado) al final. En resumen: los datos de Ubicloud y de
> GitHub Actions están verificados en documentación oficial y el workflow está validado
> offline, pero **ni el workflow ni el build cruzado se han ejecutado todavía de principio
> a fin**.

## 1. Qué es Ubicloud y por qué usarlo

[Ubicloud](https://www.ubicloud.com/) ofrece **runners gestionados para GitHub Actions**
(«Ubicloud Managed Runners»): GitHub Actions los trata como runners autoalojados y
Ubicloud los cobra por minuto. Se conectan instalando la GitHub App **Ubicloud Managed
Runners** y cambiando el `runs-on:` del workflow por una etiqueta como
`ubicloud-standard-16`.

Por qué encaja con Kürüf:

- **Crédito gratuito de $2,50/mes por cuenta.** Con el runner `ubicloud-standard-16`
  (16 vCPU / 64 GB RAM, ~$0,010/min = ~$0,60/h) da para **250 minutos** (~4 h 10 min),
  que es justo lo que debería ocupar un build con `--no-lto`.
- **No compilas en tu PC.** El PC Windows solo se usa **una vez** para empaquetar el
  toolchain (MSVC + Windows SDK); descargar Chromium, parchear y compilar ocurre entero
  en el runner.
- **Sin VM que administrar.** No hay que crear una VM, conectarse por SSH ni borrarla:
  el runner es efímero y lo aprovisiona Ubicloud por job.

| Dato | Valor |
|---|---|
| Etiqueta de `runs-on` | `ubicloud-standard-16` |
| Recursos | 16 vCPU · 64 GB RAM · almacenamiento local en bloque · IPv4 pública |
| Precio standard | ~$0,010/min (~$0,60/h) |
| Crédito mensual | $2,50/mes → **250 min** de `ubicloud-standard-16` (~4 h 10 min) |
| Precio premium (16 vCPU / 64 GB) | ~$0,016/min (~$0,96/h) — **activado por defecto; hay que desactivarlo** |
| Entorno | Linux x64, imagen tipo Ubuntu 24.04 con `sudo`; centros de datos en Alemania |
| Límite de GitHub Actions | 6 h (360 min) por job → el workflow fija `timeout-minutes: 350` |

Fuentes: [precios de Ubicloud](https://ubicloud.com/docs/about/pricing) ·
[quickstart de GitHub Actions](https://ubicloud.com/docs/github-actions-integration/quickstart) ·
[premium runners](https://ubicloud.com/docs/github-actions-integration/use-premium-runners).

## 2. Requisitos (una vez)

1. **GitHub App «Ubicloud Managed Runners» instalada** en la cuenta/organización dueña
   del repo (en esta cuenta ya está instalada). Si usas otra cuenta: Ubicloud Console →
   **GitHub Runners** → **Connect New Account** y autoriza la app en GitHub.
2. **Cuenta de Ubicloud con tarjeta** válida (Ubicloud Console → **Billing**). Ubicloud
   exige una tarjeta para crear recursos y para cobrar el excedente a fin de mes; el
   crédito de $2,50/mes se aplica automáticamente.
3. **Desactivar los runners premium** (importante para el coste):
   [Ubicloud Console](https://console.ubicloud.com/login) → **GitHub Runners** →
   **Settings** → deja **apagado** el interruptor **«Enable Premium Runners»**.
   Vienen **activados por defecto**: con ellos activos, los jobs se enrutan a la flota
   premium (CPU AMD Ryzen 9 7950X3D) a ~$0,016/min (el doble) y solo caen a standard si
   la flota premium está ocupada. Con el crédito de $2,50, los premium dan ~156 min
   (2 h 36 min), así que un build de 2–4 h casi seguro se sale del crédito.
4. **`gh` CLI autenticado** en tu PC (`gh auth status`), o hacer los mismos pasos desde la
   web de GitHub. Los comandos de esta guía usan `-R peputogamer2/kuruf`.
5. El workflow debe estar en la **rama por defecto** (`main`) del repo para poder
   lanzarlo con `gh workflow run` o desde la API.

## 3. Paso 1 — Empaquetar el toolchain en tu PC Windows (una vez)

El flujo cruzado oficial de Chromium necesita un zip con MSVC + Windows SDK que solo se
puede generar en Windows con Visual Studio instalado. En este PC ya están instalados los
requisitos:

- **Visual Studio 2026 Build Tools** con la carga «Desarrollo para escritorio con C++»
  (VS 2026, ≥ 18.0; es lo que exige Chromium 159).
- **Windows SDK 10.0.28000** (10.0.28000.2270; carpeta `10.0.28000.0`).
- **Debugging Tools for Windows** y **DIA SDK**.

Desde la raíz del repo, en PowerShell:

```powershell
# Opcional: comprobar requisitos sin empaquetar
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package-win-toolchain.ps1 -CheckOnly

# Empaquetar (tarda varios minutos)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package-win-toolchain.ps1
```

El resultado queda en:

```
%USERPROFILE%\kuruf-win-toolchain\<hash>.zip
```

El toolchain de Chromium 159 **ya está empaquetado** en este PC:

| Dato | Valor real |
|---|---|
| Archivo | `%USERPROFILE%\kuruf-win-toolchain\e77ef8522b.zip` |
| Tamaño | 1.237,4 MB |
| SHA-256 | `44133904b37cc8a1177290d06c69f0330333491293195dad11e94eeca6ceda9c` |

> **No confundas los dos hashes y no renombres el zip.**
>
> - **`3bfcb536c8`** es el `TOOLCHAIN_HASH` de Chromium 159 (`build/vs_toolchain.py`):
>   la **clave** de la variable `GYP_MSVS_HASH_3bfcb536c8`.
> - **`e77ef8522b`** es el **nombre del zip**: el `sha1[:10]` del propio archivo que
>   produce `package_from_installed.py` (el **valor** de esa variable).
>
> `scripts/build-chromium-cross-win.sh` autodetecta **cualquier** `<hash>.zip` que
> cumpla `^[0-9a-f]{10}\.zip$` en `--toolchain-dir` y exporta
> `GYP_MSVS_HASH_<TOOLCHAIN_HASH del árbol>=<basename>` (para Chromium 159:
> `GYP_MSVS_HASH_3bfcb536c8=e77ef8522b`). Por eso el zip **no** se llama
> `3bfcb536c8.zip`: ese es el hash de la clave, no el nombre del archivo (el nombre es
> el sha1[:10] del contenido del zip). El workflow valida solo que el basename sea
> `<hash>.zip` (10 hex) y avisa si alguien usa `3bfcb536c8.zip`.

## 4. Paso 2 — Subir el zip como asset de un Release

El workflow descarga el zip con `curl` desde una **URL https pública** (sin
autenticación), así que el asset debe ser público. La forma más sencilla es un Release
del propio repo. Desde PowerShell:

```powershell
cd $env:USERPROFILE\kuruf-win-toolchain

# Si el Release "toolchain-win-159" aún no existe: lo crea con el zip como asset
gh release create toolchain-win-159 e77ef8522b.zip -R peputogamer2/kuruf `
  -t "Toolchain Windows 159" `
  -n "Toolchain MSVC + Windows SDK 10.0.28000 para compilacion cruzada Linux -> Windows de Kürüf (Chromium 159)."

# Si el Release ya existe y solo quieres subir o reemplazar el asset
gh release upload toolchain-win-159 e77ef8522b.zip -R peputogamer2/kuruf --clobber
```

El asset debe llamarse **`e77ef8522b.zip`** (el nombre real que generó
`package-win-toolchain.ps1`; no lo renombres a `3bfcb536c8.zip`). La URL pública del
asset queda así (es la que se pasa al workflow):

```
https://github.com/peputogamer2/kuruf/releases/download/toolchain-win-159/e77ef8522b.zip
```

También se puede hacer desde la web: **Releases → Draft a new release**, etiqueta
`toolchain-win-159`, adjuntar `e77ef8522b.zip` y publicar. Comprueba en una ventana de
incógnito que la URL descarga sin pedir sesión, y que el SHA-256 del archivo coincide
con `44133904b37cc8a1177290d06c69f0330333491293195dad11e94eeca6ceda9c`:

```powershell
Get-FileHash .\e77ef8522b.zip -Algorithm SHA256
```

> El nombre del zip es el sha1[:10] del propio archivo: si algún día reempaquetas el
> toolchain (otra versión de Chromium u otra máquina), el archivo se llamará distinto y
> tendrá otro SHA-256; usa su nombre real y sustitúyelo también en la URL. El tag del
> Release (`toolchain-win-159`) es solo un nombre; lo que manda es el nombre del archivo
> descargado.

## 5. Paso 3 — Lanzar el workflow

```powershell
gh workflow run build-windows-cross.yml -R peputogamer2/kuruf `
  -f toolchain_url=https://github.com/peputogamer2/kuruf/releases/download/toolchain-win-159/e77ef8522b.zip
```

Equivalente en la web: **Actions → Build Windows (cross, Ubicloud) → Run workflow**.

Inputs del workflow (`workflow_dispatch`):

| Input | Tipo | Defecto | Efecto |
|---|---|---|---|
| `toolchain_url` | string, obligatorio | — | URL https pública del zip; el asset debe llamarse `<hash>.zip` (10 hex: sha1[:10] del zip; el real es `e77ef8522b.zip`) |
| `no_lto` | boolean | `true` | Añade `--no-lto`: sin ThinLTO (enlaza más rápido, menos RAM, binario algo más grande) |
| `with_win_patches` | boolean | `false` | Añade `--with-win-patches`: aplica los 25 parches de Windows de ungoogled-chromium-windows (experimental en cruzado). Por defecto el script ya aplica el subconjunto seguro para host Linux |
| `targets` | string | `mini_installer` | Objetivos de ninja separados por comas; vacío = `mini_installer` |
| `fail_on_unused_args` | boolean | `false` | Añade `--fail-on-unused-args` a `gn gen` (falla si hay args GN no usados) |

Ejemplo con opciones explícitas:

```powershell
gh workflow run build-windows-cross.yml -R peputogamer2/kuruf `
  -f toolchain_url=https://github.com/peputogamer2/kuruf/releases/download/toolchain-win-159/e77ef8522b.zip `
  -f no_lto=true -f with_win_patches=false -f targets=mini_installer -f fail_on_unused_args=false
```

Seguir la ejecución:

```powershell
gh run list --workflow=build-windows-cross.yml -R peputogamer2/kuruf --limit 5
gh run watch <ID> -R peputogamer2/kuruf --exit-status
# Si falla:
gh run view <ID> -R peputogamer2/kuruf --log-failed
```

Qué hace el workflow (`build-windows-cross`, `runs-on: ubicloud-standard-16`,
`timeout-minutes: 350`, `permissions: contents: read`):

1. `actions/checkout@v4`.
2. Instala `git python3 python3-pip curl patch xz-utils lsb-release file` con `apt-get`.
3. Valida `toolchain_url` (https y basename `<hash>.zip` de 10 hex, sin exigir que sea
   `3bfcb536c8`; avisa si se usa `3bfcb536c8.zip`), descarga el zip en
   `$HOME/win_toolchain/<hash>.zip`, comprueba que pesa **> 50 MB** y calcula su SHA-256.
4. Ejecuta `scripts/build-chromium-cross-win.sh --check` (comprueba Python, patch, RAM,
   disco libre ≥ 100 GB en `$RUNNER_TEMP/kuruf-cross-win` y presencia del toolchain).
5. Ejecuta el build con los argumentos construidos en un array de bash a partir de
   variables de entorno (los inputs nunca se interpolan en el shell):

   ```bash
   bash scripts/build-chromium-cross-win.sh \
     --work-dir "$RUNNER_TEMP/kuruf-cross-win" \
     --toolchain-dir "$HOME/win_toolchain" --all \
     [--no-lto] [--with-win-patches] [--fail-on-unused-args] [--target "..."]
   ```

6. Muestra tamaño y SHA-256 de `mini_installer.exe` (y de `chrome.exe` si existe; si se
   pidieron otros `targets` sin `mini_installer`, resume `chrome.exe`).
7. Sube el artefacto `kuruf-win-cross-<run_number>` con `actions/upload-artifact@v4`
   (`mini_installer.exe` y `chrome.exe` si existe; caduca a los 7 días; `overwrite: true`
   para que reintentar el run no choque con el artefacto anterior).
8. Escribe un resumen en el **Summary** de la ejecución: runner, estado, duración,
   toolchain (tamaño y SHA-256), flags, targets, tamaño/SHA-256 del resultado y enlace.

La concurrencia es `group: build-windows-cross` con `cancel-in-progress: false`: si
lanzas otra ejecución mientras hay una en marcha, **no** se cancela la que está
compilando; la nueva queda pendiente. GitHub solo guarda una ejecución pendiente por
grupo: si encolas varias, la pendiente anterior se sustituye por la última.

## 6. Paso 4 — Descargar y probar el resultado

```powershell
# Descarga todos los artefactos del run en .\kuruf-win-cross-<run_number>\
gh run download <ID> -R peputogamer2/kuruf

# O solo el artefacto concreto en una carpeta concreta
gh run download <ID> -R peputogamer2/kuruf -n kuruf-win-cross-<run_number> -D dist

# Verificar la integridad (compara con el SHA-256 del resumen del run)
Get-FileHash .\kuruf-win-cross-<run_number>\mini_installer.exe -Algorithm SHA256
```

En la web: ejecución → **Artifacts** → `kuruf-win-cross-<run_number>`. El artefacto
contiene `mini_installer.exe` (y `chrome.exe` si se compiló). Copia el instalador a un
Windows real y pruébalo: instalar, abrir Kürüf, navegar y comprobar que no hay procesos
ni llamadas de fondo (ver `docs/CHROMIUM_FORK.md`). El binario no está firmado, así que
SmartScreen puede avisar; es esperable.

## 7. Coste y tiempo esperados

- **Tiempo**: ~2–4 h de compilación en 16 vCPU (estimación; depende de la red, de la
  caché y de `--no-lto`). Añade unos minutos de checkout, dependencias, descarga del
  toolchain (1.237,4 MB), `gclient sync` y subida del artefacto.
- **Se cobra todo el tiempo del job**, no solo el paso de compilación, y **también los
  intentos fallidos** (si falla a la hora, son ~60 min de crédito).
- **Cómo se cobra**: el crédito mensual de $2,50 se aplica automáticamente; el excedente
  se cobra a la tarjeta a fin de mes (facturación por minuto, según Ubicloud). El crédito
  es de $2,50/mes; dos ejecuciones en el mismo mes suman minutos contra el mismo crédito.

| Concepto | Standard (`ubicloud-standard-16`) | Premium (si **no** lo desactivas) |
|---|---|---|
| Precio por minuto | ~$0,010 | ~$0,016 |
| Precio por hora | ~$0,60 | ~$0,96 |
| Crédito $2,50/mes equivale a | **250 min** = 4 h 10 min | ~156 min = 2 h 36 min |
| Build de 2 h (120 min) | $1,20 → dentro del crédito | $1,92 → dentro del crédito |
| Build de 4 h (240 min) | $2,40 → dentro, quedan ~10 min | $3,84 → **~$1,34 de exceso** |
| Cada hora extra | **$0,60** | **$0,96** |
| Si se agota `timeout-minutes: 350` (5 h 50 min) | $3,50 → hasta **~$1,00 de exceso** | $5,60 → hasta **~$3,10 de exceso** |

> Con `no_lto=true` (por defecto) el margen mejora. Si tu build se acerca a las 4 h, el
> exceso se cobra a la tarjeta. Para limitar sorpresas, en Ubicloud → **Billing** hay
> alertas de uso y *spending cutoffs* (Ubicloud los revisa cada 5 min; el corte no detiene
> un runner ya arrancado, pero rechaza nuevos runners). Las cuentas nuevas traen por
> defecto una alerta de $250 y un corte de $1000, demasiado altos para un gasto de unos
> pocos dólares: ajústalos si quieres un tope realista.

## 8. Qué hacer al terminar

- [ ] Descargar el artefacto (`gh run download <ID>`) y verificar su SHA-256 contra el
      resumen del run.
- [ ] Probar `mini_installer.exe` en un Windows real (instalar, abrir, navegar, revisar
      que no hay procesos/llamadas de fondo).
- [ ] Revisar en Ubicloud (Billing / uso) cuántos minutos consumió la ejecución.
- [ ] Confirmar que **«Enable Premium Runners» sigue desactivado** en Ubicloud Console →
      GitHub Runners → Settings.
- [ ] No hay VM que borrar: el runner de Ubicloud es efímero. El artefacto de Actions
      caduca solo a los 7 días.
- [ ] Opcional: borrar ejecuciones antiguas de Actions o el asset del Release si no
      quieres mantener público el toolchain (1,24 GB). Si vas a repetir el build, el
      mismo `toolchain_url` sirve, pero cada ejecución consume minutos nuevos.

## 9. Avisos honestos y qué hacer si falla

- **El flujo cruzado no se ha ejecutado end-to-end todavía.** El script
  `scripts/build-chromium-cross-win.sh` está verificado offline (sintaxis + vendors), y
  este workflow está validado offline (YAML + lógica de argumentos), pero el primer run
  real es la verdadera prueba. Puede fallar por hooks de `gclient`, args GN no usados en
  cruzado, herramientas de host, etc. Es lo esperado en el primer intento.
- **Si falla**, mira `gh run view <ID> --log-failed` y la sección «Riesgos y qué hacer si
  falla» de [`docs/CROSS_WIN.md`](CROSS_WIN.md): nombre del zip (sha1[:10], p. ej.
  `e77ef8522b.zip`; no `3bfcb536c8.zip`), `gn gen` con args
  no usados (`--no-lto`, `--fail-on-unused-args`), hooks de `gclient` reanudables,
  `--with-win-patches` experimental, etc. El paso «Comprobar requisitos» (`--check`) y
  el resumen del run ya te dicen si faltó disco, RAM o el toolchain.
- **El zip del toolchain contiene binarios de Microsoft** (MSVC y Windows SDK).
  Publicarlo como asset de un Release público lo hace descargable por cualquiera;
  revisa la licencia de Visual Studio/SDK antes de hacerlo público. El workflow solo
  descarga URLs https públicas sin credenciales; un repo privado o un enlace firmado
  requeriría adaptar la descarga.
- **Estimaciones**: la duración de 2–4 h y el tamaño del instalador son orientativos, no
  medidos en este repo (el zip del toolchain sí está medido: 1.237,4 MB). Precios,
  crédito y condiciones de Ubicloud son los publicados oficialmente y pueden cambiar.
- **Alternativas si Ubicloud no sirve o el crédito no alcanza**:
  - VM Linux por horas con el mismo script y el mismo zip: Hetzner CCX43/CCX53
    (~€0,44–0,86/h), DigitalOcean 16/64, etc. Ver `docs/CROSS_WIN.md` §5 y
    `docs/CLOUD_BUILD.md`.
  - Créditos de otras nubes (GCP $300/90 días, Azure $200/30 días, Oracle, Vultr…) para
    una VM Linux o Windows; trampas y costes en `docs/CLOUD_BUILD.md` §3–4.
  - Build nativo en Windows con `scripts/build-chromium.ps1` en una VM Windows Server
    2022 (`docs/CLOUD_BUILD.md` §5).

## Estado

| Elemento | Estado |
|---|---|
| Runners gestionados de Ubicloud para GitHub Actions (etiqueta `ubicloud-standard-16`, 16 vCPU / 64 GB, almacenamiento local + IPv4, ~$0,010/min; crédito $2,50/mes; premium 16/64 a ~$0,016/min activados por defecto y desactivables en GitHub Runners → Settings; runners en Alemania, Ubuntu 24.04 con `sudo`) | ✅ Verificado en docs oficiales de Ubicloud (30-dic-2026) |
| Límite de 6 h por job en GitHub Actions, `workflow_dispatch` con inputs `string`/`boolean` (booleanos convertidos a `true`/`false` en `env`), `permissions: contents: read`, `concurrency`, `actions/upload-artifact@v4` (`if-no-files-found`, `overwrite`, `retention-days`), `GITHUB_STEP_SUMMARY` | ✅ Verificado en docs oficiales de GitHub / código de `upload-artifact@v4` |
| Toolchain empaquetado en el PC Windows: `e77ef8522b.zip` (1.237,4 MB, SHA-256 `44133904b37cc8a1177290d06c69f0330333491293195dad11e94eeca6ceda9c`); `3bfcb536c8` es el `TOOLCHAIN_HASH` (clave `GYP_MSVS_HASH_3bfcb536c8`), no el nombre del zip | ✅ Hecho (empaquetado en el PC del usuario) |
| Flujo cruzado oficial de Chromium (`docs/win_cross.md`), `TOOLCHAIN_HASH=3bfcb536c8` para Chromium 159 y autodetección de `resolve_toolchain` de cualquier `^[0-9a-f]{10}\.zip$` | ✅ Verificado en el árbol de Chromium 159 y en `scripts/build-chromium-cross-win.sh` |
| YAML de `.github/workflows/build-windows-cross.yml` (sin tabs, parsea con PyYAML, inputs solo por `env:`, sin expresiones `${{ }}` dentro de `run:`) | 🧪 Validado offline |
| Sintaxis bash de los `run:` y lógica de argumentos/validación (probada con mocks: flags, `targets` vacío/válido/inyección, nombre y hash del zip) | 🧪 Validado offline |
| Ejecución real del workflow en GitHub Actions sobre un runner de Ubicloud | ⏳ **No probado** |
| Build cruzado completo (`--fetch` + `--apply` + `--build`) y `mini_installer.exe` funcional | ⏳ **No probado** end-to-end |
| Subida del zip a un Release público y descarga por el workflow | ⏳ Pendiente (el zip ya existe; falta publicarlo como asset) |
| Duración real (~2–4 h), consumo de minutos y cobro exacto del excedente | ⏳ Estimado (no medido en este repo; condiciones vigentes de Ubicloud) |
