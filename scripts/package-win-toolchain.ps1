# SPDX-License-Identifier: GPL-3.0-or-later
<#
.SYNOPSIS
  Empaqueta el toolchain de Windows (MSVC + Windows SDK) para compilar Chromium
  para Windows desde Linux (compilación cruzada oficial de Chromium).

.DESCRIPTION
  Se ejecuta UNA VEZ en un PC Windows con Visual Studio 2026 y el Windows SDK
  10.0.28000.x instalados. Genera <hash>.zip (el paquete de toolchain que espera
  `depot_tools/win_toolchain` en un host Linux) usando el script oficial
  `win_toolchain/package_from_installed.py` de depot_tools.

  Después:
    1. Copia <hash>.zip a la VM Linux (p. ej. scp a /root/win_toolchain/).
    2. Ejecuta en la VM Linux:
       scripts/build-chromium-cross-win.sh --work-dir ~/kuruf-cross-win \
         --toolchain-dir ~/win_toolchain --all
       (el script detecta el zip y el hash automáticamente).

  Requisitos (Chromium 159.0.8154.112):
    - Visual Studio 2026 (>= 18.0) con "Desarrollo para escritorio con C++"
      (carga NativeDesktop; se recomienda también ATLMFC e incluir los
       componentes ARM64 si no se pasa -WithArm... en ese caso se usa --noarm).
    - Windows 11 SDK 10.0.28000.2270 (carpeta 10.0.28000.0) y SDK Debugging Tools.
    - Git, Python 3.9+ y conexión a Internet (para clonar depot_tools si falta).

.PARAMETER OutDir
  Carpeta de salida para <hash>.zip (por defecto: %USERPROFILE%\kuruf-win-toolchain).

.PARAMETER WorkDir
  Carpeta de trabajo para clonar depot_tools (por defecto: <OutDir>\work).

.PARAMETER DepotTools
  Ruta a un depot_tools ya existente. Si se omite se usa/clona en <WorkDir>\depot_tools.

.PARAMETER VsVersion
  Versión de Visual Studio a empaquetar (por defecto 2026, la única soportada por
  el script oficial actual).

.PARAMETER WinSdk
  Versión de carpeta del Windows SDK (por defecto 10.0.28000.0, la que exige
  Chromium 159).

.PARAMETER WithArm
  Incluir los componentes ARM64 (si no se pasa, se usa --noarm; solo se necesita
  x64 para compilar Windows x64).

.PARAMETER CheckOnly
  Solo comprobar requisitos, sin ejecutar el empaquetado.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package-win-toolchain.ps1 -CheckOnly
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package-win-toolchain.ps1
#>
[CmdletBinding()]
param(
    [string]$OutDir = "",
    [string]$WorkDir = "",
    [string]$DepotTools = "",
    [string]$VsVersion = "2026",
    [string]$WinSdk = "10.0.28000.0",
    [switch]$WithArm,
    [switch]$CheckOnly
)

$ErrorActionPreference = "Stop"
$pf86 = [Environment]::GetFolderPath('ProgramFilesX86')

function Write-Step([string]$msg) { Write-Host "==> $msg" -ForegroundColor Cyan }
function Write-Ok([string]$msg) { Write-Host "    OK: $msg" -ForegroundColor Green }
function Write-Warn([string]$msg) { Write-Host "    AVISO: $msg" -ForegroundColor Yellow }
function Fail([string]$msg) { Write-Host "ERROR: $msg" -ForegroundColor Red; exit 1 }

if (-not $OutDir) { $OutDir = Join-Path $env:USERPROFILE "kuruf-win-toolchain" }
if (-not $WorkDir) { $WorkDir = Join-Path $OutDir "work" }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$WorkDir = (Resolve-Path $WorkDir).Path

Write-Host "Kürüf — empaquetado del toolchain de Windows para compilación cruzada Linux->Windows"
Write-Host "  Chromium 159.0.8154.112 · VS $VsVersion · Windows SDK $WinSdk · GYP_MSVS_HASH_3bfcb536c8"
Write-Host ""

# ---------------------------------------------------------------------------
# 1. Python 3
# ---------------------------------------------------------------------------
Write-Step "Comprobando Python 3.9+"
$python = $null
foreach ($cand in @("python", "python3", "py")) {
    $cmd = Get-Command $cand -ErrorAction SilentlyContinue
    if ($cmd) {
        try {
            $verOut = & $cmd.Source --version 2>&1 | Out-String
            if ($verOut -match 'Python\s+3\.(\d+)') {
                $minor = [int]$Matches[1]
                if ($minor -ge 9) { $python = $cmd.Source; break }
            }
        } catch { }
    }
}
if (-not $python) { Fail "No se encontró Python 3.9+. Instálalo desde https://www.python.org/downloads/ y vuelve a intentarlo." }
& $python --version
Write-Ok "Python: $python"

# ---------------------------------------------------------------------------
# 2. Visual Studio 2026
# ---------------------------------------------------------------------------
Write-Step "Buscando Visual Studio $VsVersion (>= 18.0)"
$vsPath = ""
$vswhere = Join-Path $pf86 "Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vswhere) {
    $vsArgs2026 = @("-latest", "-products", "*", "-version", "[18.0,19.0)", "-property", "installationPath")
    $vsPath = & $vswhere @vsArgs2026 2>$null | Select-Object -First 1
    if (-not $vsPath) {
        # Fallback: cualquier VS con herramientas C++ x64 (y comprobar que sea 2026/18.x)
        $vsArgsAny = @("-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath")
        $candidate = & $vswhere @vsArgsAny 2>$null | Select-Object -First 1
        if ($candidate -and ($candidate -match '2026|\\18\\.')) { $vsPath = $candidate }
    }
    if ($vsPath) { $vsPath = ($vsPath | Out-String).Trim() }
}
if (-not $vsPath) {
    $guess = @(
        "C:\Program Files\Microsoft Visual Studio\2026\Community",
        "C:\Program Files\Microsoft Visual Studio\2026\Professional",
        "C:\Program Files\Microsoft Visual Studio\2026\Enterprise",
        "C:\Program Files\Microsoft Visual Studio\2026\BuildTools",
        "C:\Program Files (x86)\Microsoft Visual Studio\2026\BuildTools"
    ) | Where-Object { Test-Path (Join-Path $_ "VC\Tools\MSVC") } | Select-Object -First 1
    if ($guess) { $vsPath = $guess }
}
if (-not $vsPath) {
    Fail @"
No se encontró Visual Studio 2026. Chromium 159 exige Visual Studio 2026 (>= 18.0).
Instala Visual Studio Build Tools 2026 con la carga de trabajo "Desarrollo para escritorio con C++":
  https://visualstudio.microsoft.com/downloads/  (o el instalador de Build Tools)
Añade también:
  - Componente "Herramientas de compilación de C++ para ARM64" (o usa -WithArm... no: sin ARM se usa --noarm)
  - Windows 11 SDK 10.0.28000.2270 (se instala desde el propio instalador de VS o desde
    https://developer.microsoft.com/en-us/windows/downloads/windows-sdk/)
"@
}
Write-Ok "Visual Studio: $vsPath"

# ---------------------------------------------------------------------------
# 3. Windows SDK
# ---------------------------------------------------------------------------
Write-Step "Comprobando Windows SDK $WinSdk"
$sdkRoot = Join-Path $pf86 "Windows Kits\10"
$umHeader = Join-Path $sdkRoot "Include\$WinSdk\um\Windows.h"
$ucrtHeader = Join-Path $sdkRoot "Include\$WinSdk\ucrt\stdio.h"
$libKernel = Join-Path $sdkRoot "Lib\$WinSdk\um\x64\kernel32.lib"
if (-not ((Test-Path $umHeader) -and (Test-Path $ucrtHeader) -and (Test-Path $libKernel))) {
    $found = @()
    if (Test-Path (Join-Path $sdkRoot "Include")) {
        $found = Get-ChildItem (Join-Path $sdkRoot "Include") -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -match '^10\.0\.\d+\.\d+$' } | Select-Object -ExpandProperty Name
    }
    Fail @"
No se encontró el Windows SDK $WinSdk en $sdkRoot.
Versiones de SDK detectadas: $(if ($found) { $found -join ', ' } else { 'ninguna' }).
Chromium 159 exige el Windows 11 SDK 10.0.28000.2270 (carpeta 10.0.28000.0).
Instálalo desde el instalador de Visual Studio (Componentes individuales -> SDK de Windows 11)
o desde https://developer.microsoft.com/en-us/windows/downloads/windows-sdk/
"@
}
Write-Ok "Windows SDK $WinSdk presente"

# ---------------------------------------------------------------------------
# 4. depot_tools
# ---------------------------------------------------------------------------
Write-Step "Preparando depot_tools"
if ($DepotTools) {
    $depotDir = $DepotTools
} else {
    $depotDir = Join-Path $WorkDir "depot_tools"
    if (-not (Test-Path (Join-Path $depotDir "win_toolchain\package_from_installed.py"))) {
        $git = Get-Command git -ErrorAction SilentlyContinue
        if (-not $git) { Fail "Se necesita git para clonar depot_tools (o pasa -DepotTools RUTA)." }
        Write-Host "    clonando depot_tools en $depotDir …"
        & git clone --depth 1 https://chromium.googlesource.com/chromium/tools/depot_tools.git $depotDir
        if ($LASTEXITCODE -ne 0) { Fail "Falló el clonado de depot_tools." }
    }
}
$pfi = Join-Path $depotDir "win_toolchain\package_from_installed.py"
if (-not (Test-Path $pfi)) { Fail "No existe $pfi. Revisa -DepotTools." }
Write-Ok "depot_tools: $depotDir"

# vswhere no lista "Visual Studio Build Tools" salvo con '-products *'. El
# script oficial llama a 'vswhere.exe -prerelease' y falla si solo hay Build
# Tools; añadimos '-products *' a esa línea (idempotente) en nuestra copia.
$pfiText = [IO.File]::ReadAllText($pfi, [Text.Encoding]::UTF8)
if ($pfiText -notmatch 'vswhere\.exe -prerelease -products \*') {
    $patched = $pfiText.Replace('r"\vswhere.exe -prerelease"', 'r"\vswhere.exe -prerelease -products *"')
    if ($patched -eq $pfiText) {
        Write-Warn "No se pudo parchear vswhere en package_from_installed.py (¿cambió el script oficial?)"
    } else {
        [IO.File]::WriteAllText($pfi, $patched, (New-Object Text.UTF8Encoding($false)))
        Write-Ok "parcheado vswhere (-products *) en package_from_installed.py para detectar Build Tools"
    }
}

# ---------------------------------------------------------------------------
# 5. Empaquetar
# ---------------------------------------------------------------------------
$armArgs = @()
if (-not $WithArm) { $armArgs += "--noarm" }

if ($CheckOnly) {
    Write-Step "CheckOnly: requisitos comprobados. Se ejecutaría:"
    Write-Host "  cd `"$depotDir\win_toolchain`""
    Write-Host "  `"$python`" package_from_installed.py $VsVersion -w $WinSdk $($armArgs -join ' ')"
    exit 0
}

Write-Step "Ejecutando package_from_installed.py $VsVersion -w $WinSdk $($armArgs -join ' ') (puede tardar varios minutos y ~2 GB de disco)"
$toolchainDir = Join-Path $depotDir "win_toolchain"
Push-Location $toolchainDir
$before = @(Get-ChildItem -Filter "*.zip" -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
try {
    & $python "package_from_installed.py" $VsVersion -w $WinSdk @armArgs
    $code = $LASTEXITCODE
} finally {
    Pop-Location
}
if ($code -ne 0) { Fail "package_from_installed.py terminó con código $code." }

$zips = @(Get-ChildItem $toolchainDir -Filter "*.zip" -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^[0-9a-f]{10}\.zip$' } |
    Sort-Object LastWriteTime -Descending)
if (-not $zips -or $zips.Count -eq 0) { Fail "No se generó ningún <hash>.zip en $toolchainDir" }
$zip = $zips[0]
# Si había zips antiguos, nos quedamos con el más reciente (y avisamos si cambió).
$hash = $zip.BaseName
$dest = Join-Path $OutDir $zip.Name
Copy-Item $zip.FullName $dest -Force
$sizeMb = [math]::Round((Get-Item $dest).Length / 1MB, 1)
$sha256 = (Get-FileHash $dest -Algorithm SHA256).Hash.ToLowerInvariant()
$newHash = $hash

Write-Host ""
Write-Step "Toolchain empaquetado"
Write-Host "  ZIP:   $dest ($sizeMb MB)"
Write-Host "  Hash:  $newHash   (nombre del zip sin .zip)"
Write-Host "  SHA256: $sha256"
Write-Host ""
Write-Host "Siguiente paso (en la VM Linux, p. ej. Hetzner CCX53 con Ubuntu 24.04):"
Write-Host "  1) Copia el ZIP (crea antes el directorio):"
Write-Host "       ssh root@IP 'mkdir -p /root/win_toolchain'"
Write-Host "       scp `"$dest`" root@IP:/root/win_toolchain/"
Write-Host "  2) En la VM:"
Write-Host "       git clone https://github.com/peputogamer2/kuruf.git"
Write-Host "       cd kuruf"
Write-Host "       ./scripts/build-chromium-cross-win.sh --work-dir `$HOME/kuruf-cross-win --toolchain-dir /root/win_toolchain --all"
Write-Host "     (el script detecta el zip, exporta DEPOT_TOOLS_WIN_TOOLCHAIN_BASE_URL y"
Write-Host "      GYP_MSVS_HASH_3bfcb536c8=$newHash y compila el mini_installer.exe)"
Write-Host ""
Write-Host "Nota: si Chromium 159 cambia el TOOLCHAIN_HASH (build/vs_toolchain.py), el script cruzado"
Write-Host "      lo lee del propio árbol; el valor para 159.0.8154.112 es 3bfcb536c8."
Write-Host "No renombres el ZIP: el nombre <hash>.zip ES el valor que espera gclient."
exit 0
