# Compilar Kürüf (Chromium) en la nube

Esta guía explica cómo compilar el fork de Chromium de Kürüf
(**Chromium 159.0.8154.112 + parches de ungoogled-chromium 159.0.8154.112-1 +
`chromium/args.gn` + overlay**) en una máquina alquilada por horas o usando créditos
gratuitos. Precios consultados el **30-dic-2026** (aproximados, sin IVA; cambian).

> **Estado**: los scripts `scripts/build-chromium.sh` / `.ps1` están escritos y
> verificados offline (`scripts/verify-fork.py`), pero **no se ha ejecutado un build
> completo** todavía (en la máquina de desarrollo no hay Visual Studio ni ~100 GB
> libres ni RAM suficiente). Trata esta guía como el procedimiento a seguir; si algo
> falla en el primer build real, se corrige en el momento.

## Requisitos de la máquina

| Recurso | Mínimo | Recomendado |
|---|---|---|
| CPU | 8 vCPU | 16–32 vCPU |
| RAM | 16 GB (+ swap) | 64 GB |
| Disco | 150 GB SSD | 250–360 GB SSD/NVMe |
| Sistema | Ubuntu 22.04/24.04 x86_64 | Ubuntu 24.04 x86_64 |

Tiempo y coste orientativos: ~6–8 h con 8 vCPU · ~3–4 h con 16 vCPU · ~2–3 h con
30–32 vCPU. La descarga de fuentes añade 30–60 min.

## 1. Recomendación principal: Hetzner Cloud CCX43

- **16 vCPU dedicados · 64 GB RAM · 360 GB NVMe** · ~**€0,44/h** → build de 3–4 h ≈
  **€1,5–1,8**.
- Enlace: https://www.hetzner.com/cloud/general-purpose · consola:
  https://console.hetzner.cloud
- Si CCX43 está agotado: **CCX53** (32 vCPU/128 GB/600 GB, ~€0,86/h) en el mismo
  enlace, o las alternativas de la sección 2.

### Paso a paso en Hetzner

1. Crea la cuenta en https://console.hetzner.cloud (tarjeta o PayPal; a veces piden
   verificación de identidad) y un proyecto.
2. **Add Server**:
   - Location: Ashburn/Hillsboro (EE. UU.) o Falkenstein/Nuremberg/Helsinki (UE).
   - Image: **Ubuntu 24.04**.
   - Type: **CCX43** (General Purpose, vCPU dedicados).
   - SSH key: añade tu clave pública.
   - El plan incluye 360 GB de disco; no hace falta volumen extra.
3. Conéctate: `ssh root@IP_DEL_SERVIDOR`.
4. Prepara el repo y las herramientas básicas:

   ```bash
   apt-get update
   apt-get install -y git python3 patch curl ca-certificates xz-utils
   git clone https://github.com/peputogamer2/kuruf.git
   cd kuruf
   ```

5. Descarga de Chromium y sincronización (~30–60 min):

   ```bash
   ./scripts/build-chromium.sh --fetch --work-dir "$HOME/kuruf-build"
   ```

6. Dependencias del build de Chromium (una vez; 5–15 min):

   ```bash
   sudo "$HOME/kuruf-build/src/build/install-build-deps.sh" --no-prompt
   ```

7. Aplica los parches de ungoogled-chromium y la sustitución de dominios (~5–15 min):

   ```bash
   ./scripts/build-chromium.sh --apply --work-dir "$HOME/kuruf-build"
   ```

8. Compila (~1,5–3 h con 16 vCPU; usa `NINJA_JOBS=12` si quieres limitar RAM/CPU):

   ```bash
   ./scripts/build-chromium.sh --build --work-dir "$HOME/kuruf-build"
   ```

9. Empaqueta y descarga el resultado (ajusta la lista de archivos a lo que genere
   `out/kuruf`; lo mínimo suele ser el binario `chrome`, `chrome_sandbox`, locales,
   recursos, `.pak`, `.bin`/`.dat` y librerías `.so`):

   ```bash
   cd "$HOME/kuruf-build/src/out/kuruf"
   mkdir -p "$HOME/kuruf-dist"
   cp -a chrome chrome_sandbox icudtl.dat v8_context_snapshot.bin snapshot_blob.bin \
         locales resources *.pak *.so* "$HOME/kuruf-dist/" 2>/dev/null || true
   tar -C "$HOME" -czf "$HOME/kuruf-linux-x64.tar.gz" kuruf-dist
   ```

   Desde tu PC: `scp root@IP_DEL_SERVIDOR:~/kuruf-linux-x64.tar.gz .`

10. **Borra el servidor** en la consola de Hetzner (y cualquier volumen o snapshot).
    Mientras exista, se sigue cobrando.

## 2. Alternativas (ordenadas por coste del build)

| Proveedor | Plan | vCPU / RAM / disco | Precio/h | Build (3–4 h) | Enlace |
|---|---|---|---|---|---|
| **Latitude.sh** | `vm.large` | 16 / 64 GB / 640 GB | ~$0,32 | **~$1,0–1,3** | https://www.latitude.sh/pricing |
| **RunsOn** (AWS spot) | 16 vCPU | 64 GB / EBS configurable | ~$0,005/min | ~$1,2 + disco | https://runs-on.com/pricing |
| **GCP Spot** | `c3d-standard-30` | 30 / 120 GB / + disco | ~$0,34–0,47 | ~$0,7–1,5 | https://cloud.google.com/spot-vms/pricing |
| **Hetzner** | CCX43 | 16 / 64 GB / 360 GB | ~€0,44 | ~€1,5–1,8 | https://www.hetzner.com/cloud/general-purpose |
| **Vultr** | Cloud Compute | 16 / 64 GB / 1,28 TB | ~$0,48 | ~$1,4–1,9 | https://www.vultr.com/pricing/ |
| **OVHcloud** | `b3-64` | 16 / 64 GB / 400 GB | $0,48 | ~$1,5–1,9 | https://www.ovhcloud.com/en/public-cloud/prices/ |
| **Latitude.sh** | `vm.xlarge` | 32 / 128 GB / 1,3 TB | ~$0,51 | ~$1,3–1,5 | https://www.latitude.sh/pricing |
| **Ubicloud** (runner GitHub) | standard-16 | 16 / 64 GB / 300 GB | $0,010/min | ~$2,4 | https://ubicloud.com/docs/about/pricing |
| **DigitalOcean** | 16 vCPU / 64 GB | 16 / 64 GB / SSD | ~$0,57 | ~$1,7–2,3 | https://www.digitalocean.com/pricing/droplets |
| **Hetzner** | CCX53 | 32 / 128 GB / 600 GB | ~€0,86 | ~€2,6–3,4 | https://www.hetzner.com/cloud/general-purpose |
| **OVHcloud** | `b3-128` | 32 / 128 GB / 400 GB | $0,97 | ~$2,9 | https://www.ovhcloud.com/en/public-cloud/prices/ |
| **Ubicloud** | standard-30 | 30 / 120 GB / 400 GB | $0,01875/min | ~$3,4 | https://ubicloud.com/docs/about/pricing |
| **Blacksmith** | 32 vCPU | 128 GB / 1,5 TB | $0,064/min | ~$11,5 | https://blacksmith.sh/pricing |
| **GitHub larger runner** | 32-core | (requiere plan Team/Enterprise) | $0,082/min | ~$15 | https://docs.github.com/en/billing/reference/actions-minute-multipliers |

Otras nubes con instancias por horas: Akamai/Linode https://www.linode.com/pricing/ ·
Scaleway https://www.scaleway.com/en/pricing/ · UpCloud https://upcloud.com/pricing/ ·
IONOS https://cloud.ionos.com/pricing. Contabo y netcup son mensuales (no por horas).

## 3. Créditos gratuitos (coste $0) y sus trampas

| Proveedor | Crédito | Duración | Trampa principal | Enlace |
|---|---|---|---|---|
| **Google Cloud** | **$300** | 90 días | En cuenta de prueba no se puede pedir más cuota ni crear Windows Server; con ~8 vCPU el build tarda 6–8 h. Al «Activar» (pago por uso) conservas el crédito y desbloqueas 32 vCPU. | https://cloud.google.com/free |
| **Azure** | **$200** | 30 días | Cupo bajo en cuenta gratuita y no se puede pedir aumento sin pasar a pago por uso. Permite Windows Server. | https://azure.microsoft.com/en-us/free |
| **AWS** | $100 + hasta $100 | 6 meses | Cuenta nueva: 5 vCPU on-demand y 5 spot; hay que elegir plan de pago y pedir aumento (puede tardar días). | https://aws.amazon.com/free/ |
| **Oracle Always Free** | $0 (gratis siempre) | ∞ | Solo ARM Ampere (4 OCPU / 24 GB): build muy lento (10+ h) y riesgo de reclamación de instancia. | https://www.oracle.com/cloud/free/ |
| Azure for Students | $100 | 12 meses | Requiere correo institucional; sin tarjeta. | https://azure.microsoft.com/en-us/free/students/ |
| GitHub Student Pack | Variable | — | Requiere ser estudiante. | https://education.github.com/pack |

Condiciones oficiales de GCP: https://cloud.google.com/terms/free-trial ·
precios Compute: https://cloud.google.com/compute/all-pricing

## 4. Opciones con créditos: cómo hacerlo en GCP

1. Crea la cuenta en https://console.cloud.google.com/freetrial ($300 / 90 días).
2. Revisa cupos en **IAM y administración → Cuotas** (`N2_CPUS`, `CPUS`…, región
   `us-central1`, la más barata).
3. Elige:
   - **Gratis sin activar**: VM `e2-standard-8` u `n2-standard-8` (8 vCPU / 32 GB) con
     Ubuntu 24.04 y disco `pd-balanced`/`pd-ssd` de 250 GB. Build de 6–8 h, ~$3–4 del
     crédito.
   - **Rápido**: pulsa **Activar** (conservas el crédito), pide cuota de 30–32 vCPU y
     crea `c3d-standard-30` o `n2-standard-32` con 250–300 GB SSD. Build ~2–3 h,
     ~$2–5 del crédito.
4. Crea una **alerta de presupuesto** (Facturación → Presupuestos, p. ej. $5).
5. Ejecuta los mismos pasos 3–8 de la sección 1 dentro de la VM y **borra la VM y el
   disco** al terminar.

## 5. Versión Windows

El build de la sección 1 produce un **paquete Linux**. La versión Windows se compila
**en Windows** (una VM Windows Server 2022 o un PC con Windows 10/11, **32 GB de RAM**
—64 GB recomendado—, 150–250 GB libres y **Visual Studio Build Tools** con «Desarrollo
para escritorio con C++» + **Windows 11 SDK**), con `scripts/build-chromium.ps1`
(ver `docs/CHROMIUM_FORK.md`). El PC de desarrollo actual no llega (~8 GB de RAM).

> **Compilación cruzada Linux→Windows**: es un flujo **oficial documentado** de
> Chromium (`docs/win_cross.md`, builder de CI `linux-win-cross-rel`), con limitaciones
> conocidas (Crashpad sin reportes y NaCl deshabilitado). Para desarrolladores externos
> solo exige empaquetar una vez el SDK/MSVC en un PC Windows. Kürüf lo automatiza con
> `scripts/package-win-toolchain.ps1` + `scripts/build-chromium-cross-win.sh`; guía
> completa en [`CROSS_WIN.md`](CROSS_WIN.md). Permite compilar el `.exe` en una VM Linux
> barata (Hetzner CCX53 ~2 €, DigitalOcean 16/64, GCP $300, etc.).

### Opciones de VM Windows (precios del 30-dic-2026, orientativos)

Coste total ≈ horas encendidas × precio/hora. En Windows el build completo (instalar
VS Build Tools, sincronizar fuentes, compilar y empaquetar) suele ocupar **5–7 h** con
16 vCPU / 64 GB. La imagen debe ser **Windows Server 2022 Standard con escritorio**;
evita las variantes **«Core»** (sin interfaz gráfica).

| Proveedor | Plan | Precio/h (con licencia) | Coste total aprox. | Notas |
|---|---|---|---|---|
| **Vultr** (recomendado) | Shared CPU `vc2-16c-64gb` · Windows Server 2022 Standard | $0,86/h ($320 + $256 licencia/mes) | **$5–7** | Registro sencillo; al vincular tarjeta elige «$0.00 deposit». El código `FLY300VULTR` ($300 de crédito) pide a veces un depósito de $5 si la tarjeta es rechazada; sin cupón pagas solo las horas |
| **Kamatera** | Tipo A 16 vCPU / 64 GB / 300 GB NVMe + Windows Server 2022 | ~$0,42–0,45/h ($288 + $19 licencia + disco/mes) | **~$2,6–3,2** | Facturación por minutos; sin depósito si la tarjeta pasa (si no, depósito PayPal reembolsable de $10) |
| **Cloudzy** | 16 vCPU / 64 GB DDR5 / 1,5 TB NVMe | según promo 50% ($199,98/mes) → ~$0,28–0,56/h | **~$2–3,9** | Pago por horas; **licencia Windows de evaluación (180 días)**; 14 días de devolución |
| **AWS Lightsail** | Windows 16 vCPU / 64 GB / 1,28 TB | ~$0,79/h ($574/mes) | **$3,1–4,5** | Sin cupos de EC2; cuenta AWS más engorrosa de crear |
| **Azure** (crédito $200) | `D16as_v5` Windows on-demand | $1,42/h | **$0 real** (~$6–7 del crédito) | Cuentas gratuitas con cupo bajo y sin aumentos hasta pasar a pago por uso |
| **Oracle** (crédito $300) | shape flexible x86 16 OCPU / 64 GB + licencia OCI | variable | **$0 real** (~$5–10 del crédito) | Windows permitido en la prueba; registro más exigente |
| **Google Cloud** (crédito $300) | `n2-standard-16` Windows | ~$1,4–1,6/h | **$0 real** (~$6–8 del crédito) | Windows solo tras «Activar» la cuenta (conservas el crédito) |

Otras alternativas sin riesgo: **Vultr 8 vCPU / 32 GB** (~$0,43/h, 8–10 h →
~$3,5–4,5; cargar $5 de saldo) y **Azure Spot Windows** (~$0,30/h → ~$1,2–1,5, con
riesgo de desalojo y sin poder usar el crédito gratuito).

### Pasos en la VM Windows

1. Crea la VM con Windows Server 2022 **Standard** (escritorio), 16 vCPU / 64 GB /
   250–300 GB SSD, y conéctate por **Escritorio Remoto**.
2. Instala **Visual Studio Build Tools** (carga «Desarrollo para escritorio con C++» +
   Windows 11 SDK), **Git**, **Python 3** y **depot_tools**; reinicia.
3. Clona y compila:

   ```powershell
   git clone https://github.com/peputogamer2/kuruf.git
   cd kuruf
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-chromium.ps1 -WorkDir C:\kuruf-build -All
   ```

4. Empaqueta `C:\kuruf-build\src\out\kuruf` en un ZIP, descárgalo y **destruye la
   instancia** (apagarla no detiene el cobro en la mayoría de proveedores).

## 6. Checklist antes de borrar la máquina

- [ ] Descargué el paquete (`kuruf-linux-x64.tar.gz`) y verifiqué que abre.
- [ ] Borré el servidor/VM.
- [ ] Borré discos, volúmenes, snapshots, IPs flotantes y reglas extra.
- [ ] Revisé que no queden recursos en la consola de facturación.
