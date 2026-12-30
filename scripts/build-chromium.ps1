# SPDX-License-Identifier: GPL-3.0-or-later
<#
.SYNOPSIS
    Orquestador de build del fork de Chromium de Kuruf en Windows (PowerShell 5.1+).

.DESCRIPTION
    Sigue el flujo documentado de ungoogled-chromium (docs/building.md) para
    Chromium 159.0.8154.112 + ungoogled-chromium 159.0.8154.112-1:

      1. -Fetch : clona depot_tools, ejecuta `fetch --nohooks chromium`,
                  hace checkout del tag 159.0.8154.112 y `gclient sync`
                  (con hooks: descarga clang, sysroot/PDB tools, etc.).
      2. -Apply : verifica el vendor (SHA-256 + series), ejecuta
                  utils/prune_binaries.py, utils/patches.py apply y
                  utils/domain_substitution.py apply sobre el arbol.
      3. -Build : copia chromium/args.gn a <src>/out/kuruf/args.gn, prepara el
                  overlay de marca en <workdir>/kuruf-overlay, ejecuta
                  `gn gen out/kuruf` y `autoninja -C out/kuruf <targets>`.

    NO se ha ejecutado hasta el final en el entorno de desarrollo de Kuruf
    (no hay Visual Studio, depot_tools ni ~100 GB libres). La sintaxis del
    script si esta validada con PowerShell 5.1.

.PARAMETER WorkDir
    Directorio de trabajo. Contiene depot_tools/, chromium/ (con src/),
    domsubcache.tar.gz y kuruf-overlay/. Por defecto: %USERPROFILE%\kuruf-chromium-build

.PARAMETER Fetch
    Ejecuta el paso 1 (obtener fuentes de Chromium en el tag fijado).

.PARAMETER Apply
    Ejecuta el paso 2 (podar binarios, parches de ungoogled, sustitucion de dominios).

.PARAMETER Build
    Ejecuta el paso 3 (args.gn + overlay + gn gen + autoninja).

.PARAMETER All
    Equivale a -Fetch -Apply -Build.

.PARAMETER Check
    Solo comprueba requisitos y muestra el estado; no modifica nada.
    Se puede combinar con los demas pasos (primero comprueba y luego ejecuta).

.PARAMETER Target
    Objetivo(s) de ninja. Por defecto: chrome. Ejemplo: -Target chrome,chromedriver

.PARAMETER FailOnUnusedArgs
    Pasa --fail-on-unused-args a `gn gen`. Desactivado por defecto porque un
    flag valido pero no cargado en una plataforma concreta haria fallar gn.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-chromium.ps1 -Check

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-chromium.ps1 -WorkDir D:\kuruf-build -All
#>
[CmdletBinding()]
param(
    [string]$WorkDir = (Join-Path $HOME "kuruf-chromium-build"),
    [switch]$Fetch,
    [switch]$Apply,
    [switch]$Build,
    [switch]$All,
    [switch]$Check,
    [switch]$FailOnUnusedArgs,
    [string[]]$Target = @("chrome")
)

$ErrorActionPreference = "Stop"

$ChromiumVersion = "159.0.8154.112"
$UpstreamTag = "159.0.8154.112-1"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$VendorDir = Join-Path $RepoRoot "chromium\upstream\ungoogled-chromium"
$ArgsGnSrc = Join-Path $RepoRoot "chromium\args.gn"
$OverlaySrc = Join-Path $RepoRoot "chromium\overlay"
$CheckVendor = Join-Path $RepoRoot "scripts\check-chromium-vendor.py"

# ---------------------------------------------------------------------------
# Utilidades de salida
# ---------------------------------------------------------------------------
function Write-Step {
    param([string]$Message)
    Write-Host ""
    Write-Host ("==> " + $Message) -ForegroundColor Cyan
}
function Write-Info {
    param([string]$Message)
    Write-Host ("    " + $Message)
}
function Write-Ok {
    param([string]$Message)
    Write-Host ("    OK: " + $Message) -ForegroundColor Green
}
function Write-Warn {
    param([string]$Message)
    Write-Host ("    AVISO: " + $Message) -ForegroundColor Yellow
}
function Fail {
    param([string]$Message)
    Write-Host ("ERROR: " + $Message) -ForegroundColor Red
    exit 1
}

function Invoke-Checked {
    param(
        [Parameter(Mandatory = $true)][string]$Exe,
        [string[]]$Arguments = @(),
        [string]$Cwd = (Get-Location).Path
    )
    $cmd = Get-Command $Exe -ErrorAction SilentlyContinue
    if (-not $cmd) {
        Fail ("no se encuentra '" + $Exe + "' en PATH. " + ($Arguments -join " "))
    }
    Write-Info ("ejecutando: " + $Exe + " " + ($Arguments -join " "))
    Push-Location $Cwd
    try {
        & $Exe @Arguments
        $code = $LASTEXITCODE
    }
    finally {
        Pop-Location
    }
    if ($code -ne 0) {
        Fail ("'" + $Exe + "' termino con codigo " + $code)
    }
}

function Find-Python {
    # Devuelve @{ Exe = 'python'; Prefix = @() } o $null. Requiere Python >= 3.8.
    $candidates = New-Object System.Collections.ArrayList
    if (Get-Command python -ErrorAction SilentlyContinue) { [void]$candidates.Add(@("python")) }
    if (Get-Command python3 -ErrorAction SilentlyContinue) { [void]$candidates.Add(@("python3")) }
    if (Get-Command py -ErrorAction SilentlyContinue) { [void]$candidates.Add(@("py", "-3")) }
    foreach ($cand in $candidates) {
        $exe = $cand[0]
        $prefix = @()
        if ($cand.Count -gt 1) { $prefix = $cand[1..($cand.Count - 1)] }
        $probeArgs = @($prefix) + @("-c", "import sys; print(sys.version_info[0] * 100 + sys.version_info[1])")
        $out = $null
        try {
            $out = & $exe @probeArgs 2>$null
        }
        catch {
            $out = $null
        }
        if ($LASTEXITCODE -eq 0 -and $out) {
            $first = @($out)[0]
            $ver = 0
            if ([int]::TryParse(([string]$first).Trim(), [ref]$ver) -and $ver -ge 308) {
                return @{ Exe = $exe; Prefix = $prefix; Version = $ver }
            }
        }
    }
    return $null
}

function Invoke-PythonStep {
    param(
        [Parameter(Mandatory = $true)]$Py,
        [Parameter(Mandatory = $true)][string[]]$Arguments,
        [string]$Cwd = (Get-Location).Path
    )
    $all = @($Py.Prefix) + $Arguments
    Invoke-Checked -Exe $Py.Exe -Arguments $all -Cwd $Cwd
}

function Find-PatchBinary {
    $candidates = New-Object System.Collections.ArrayList
    if ($env:PATCH_BIN) { [void]$candidates.Add($env:PATCH_BIN) }
    $patchCmd = Get-Command patch -ErrorAction SilentlyContinue
    if ($patchCmd) { [void]$candidates.Add($patchCmd.Source) }
    $gitCmd = Get-Command git -ErrorAction SilentlyContinue
    if ($gitCmd) {
        $gitRoot = Split-Path -Parent (Split-Path -Parent $gitCmd.Source)
        [void]$candidates.Add((Join-Path $gitRoot "usr\bin\patch.exe"))
        [void]$candidates.Add((Join-Path $gitRoot "bin\patch.exe"))
    }
    foreach ($cand in $candidates) {
        if ($cand -and (Test-Path -LiteralPath $cand)) {
            return (Resolve-Path -LiteralPath $cand).Path
        }
    }
    return $null
}

function Get-FreeSpaceGB {
    param([string]$Path)
    try {
        $root = [System.IO.Path]::GetPathRoot([System.IO.Path]::GetFullPath($Path))
        $driveName = $root.TrimEnd("\").TrimEnd(":")
        $drive = Get-PSDrive -Name $driveName -ErrorAction Stop
        return [math]::Round($drive.Free / 1GB, 1)
    }
    catch {
        return $null
    }
}

function Get-ChromiumVersionFromTree {
    param([string]$SrcDir)
    $versionFile = Join-Path $SrcDir "chrome\VERSION"
    if (-not (Test-Path -LiteralPath $versionFile)) { return $null }
    $map = @{}
    foreach ($line in (Get-Content -LiteralPath $versionFile)) {
        if ($line -match "^\s*([A-Z]+)\s*=\s*(.+?)\s*$") {
            $map[$Matches[1]] = $Matches[2]
        }
    }
    if (-not ($map.ContainsKey("MAJOR") -and $map.ContainsKey("MINOR") -and $map.ContainsKey("BUILD") -and $map.ContainsKey("PATCH"))) {
        return $null
    }
    return ($map["MAJOR"] + "." + $map["MINOR"] + "." + $map["BUILD"] + "." + $map["PATCH"])
}

function Assert-ChromiumVersion {
    param([string]$SrcDir)
    $actual = Get-ChromiumVersionFromTree -SrcDir $SrcDir
    if (-not $actual) {
        Fail ("no se encuentra " + (Join-Path $SrcDir "chrome\VERSION") + "; ejecuta antes -Fetch")
    }
    if ($actual -ne $ChromiumVersion) {
        Fail ("el arbol esta en Chromium " + $actual + ", se esperaba " + $ChromiumVersion + ". Haz checkout del tag " + $ChromiumVersion + " (vuelve a ejecutar -Fetch).")
    }
    Write-Ok ("version de Chromium en el arbol: " + $actual)
}

# ---------------------------------------------------------------------------
# Comprobacion de requisitos
# ---------------------------------------------------------------------------
function Test-Requirements {
    param([switch]$QuietWhenOk)
    Write-Step "Comprobando requisitos (Windows / PowerShell 5.1)"

    $major = $PSVersionTable.PSVersion.Major
    Write-Info ("PowerShell " + $PSVersionTable.PSVersion.ToString() + " en " + [System.Environment]::OSVersion.VersionString)

    # git (obligatorio para Fetch; tambien aporta GNU patch en Windows)
    $git = Get-Command git -ErrorAction SilentlyContinue
    if ($git) { Write-Ok ("git: " + $git.Source) } else { Fail "falta git en PATH (https://git-scm.com/)." }

    # Python 3.8+ (obligatorio para Apply; utilidades de ungoogled)
    $py = Find-Python
    if ($py) { Write-Ok ("Python: " + $py.Exe + " " + ($py.Prefix -join " ") + " (version " + $py.Version + ")") }
    else { Fail "falta Python 3.8+ (python, python3 o py -3). Prueba: python --version" }

    # GNU patch (necesario para utils/patches.py apply)
    $patch = Find-PatchBinary
    if ($patch) { Write-Ok ("GNU patch: " + $patch) }
    else { Write-Warn "no se encuentra GNU patch (necesario para -Apply). Instala Git for Windows (incluye usr\bin\patch.exe) o define PATCH_BIN." }

    # depot_tools
    $depotTools = Join-Path $WorkDir "depot_tools"
    if (Test-Path -LiteralPath $depotTools) { Write-Ok ("depot_tools ya clonado en " + $depotTools) }
    else { Write-Info ("depot_tools se clonara en " + $depotTools + " al ejecutar -Fetch") }

    # Visual Studio Build Tools (vswhere)
    $pf86 = [System.Environment]::GetEnvironmentVariable("ProgramFiles(x86)")
    $vswhere = $null
    if ($pf86) { $vswhere = Join-Path $pf86 "Microsoft Visual Studio\Installer\vswhere.exe" }
    if ($vswhere -and (Test-Path -LiteralPath $vswhere)) {
        $vsPath = $null
        try {
            $vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        }
        catch { $vsPath = $null }
        if ($vsPath) { Write-Ok ("Visual Studio con MSVC x64: " + (@($vsPath)[0])) }
        else { Write-Warn "vswhere no encuentra Visual Studio Build Tools con MSVC x64. Instala 'Visual Studio Build Tools 2022' + 'Desktop development with C++' + Windows SDK (ver docs/CHROMIUM_FORK.md)." }
    }
    else {
        Write-Warn "no se encuentra vswhere.exe: probablemente falten Visual Studio Build Tools 2022 (carga de trabajo 'Desktop development with C++' y Windows 10/11 SDK)."
    }

    # Long paths (necesario para el arbol de Chromium en Windows)
    try {
        $lp = (Get-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" -Name "LongPathsEnabled" -ErrorAction Stop).LongPathsEnabled
        if ($lp -eq 1) { Write-Ok "LongPathsEnabled = 1" }
        else { Write-Warn "LongPathsEnabled != 1. Activa las rutas largas (reg add HKLM\SYSTEM\CurrentControlSet\Control\FileSystem /v LongPathsEnabled /t REG_DWORD /d 1 /f) y reinicia." }
    }
    catch { Write-Warn "no se pudo leer LongPathsEnabled del registro." }

    # RAM
    try {
        $ramGB = [math]::Round((Get-CimInstance -ClassName Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
        if ($ramGB -lt 8) { Write-Warn ("RAM total: " + $ramGB + " GB; se recomiendan 8-16 GB o mas para enlazar Chromium con ThinLTO.") }
        else { Write-Ok ("RAM total: " + $ramGB + " GB") }
    }
    catch { Write-Warn "no se pudo leer la RAM total." }

    # Disco
    $workParent = $WorkDir
    while ($workParent -and -not (Test-Path -LiteralPath $workParent)) {
        $parent = Split-Path -Parent $workParent
        if (-not $parent -or $parent -eq $workParent) { break }
        $workParent = $parent
    }
    if ($workParent) {
        $freeGB = Get-FreeSpaceGB -Path $workParent
        if ($null -ne $freeGB) {
            if ($freeGB -lt 100) { Write-Warn ("espacio libre en " + $workParent + ": " + $freeGB + " GB; el checkout + build de Chromium necesita ~100 GB o mas.") }
            else { Write-Ok ("espacio libre en " + $workParent + ": " + $freeGB + " GB") }
        }
    }

    # Archivos de Kuruf
    if (-not (Test-Path -LiteralPath $ArgsGnSrc)) { Fail ("falta " + $ArgsGnSrc) }
    if (-not (Test-Path -LiteralPath $OverlaySrc)) { Fail ("falta " + $OverlaySrc) }
    if (-not (Test-Path -LiteralPath $VendorDir)) { Fail ("falta " + $VendorDir) }
    Write-Ok "chromium/args.gn, chromium/overlay y vendor de ungoogled presentes"

    $srcDir = Join-Path $WorkDir "chromium\src"
    if (Test-Path -LiteralPath (Join-Path $srcDir ".git")) {
        $ver = Get-ChromiumVersionFromTree -SrcDir $srcDir
        if ($ver) { Write-Info ("arbol Chromium presente en " + $srcDir + " (version " + $ver + ")") }
        else { Write-Info ("arbol presente en " + $srcDir) }
        if (Test-Path -LiteralPath (Join-Path $srcDir ".kuruf-patched")) { Write-Ok "el arbol tiene el marcador .kuruf-patched (parches y domainsub aplicados)" }
        else { Write-Info "el arbol aun no tiene .kuruf-patched (ejecuta -Apply)" }
    }
    else {
        Write-Info ("aun no hay fuentes en " + $srcDir + " (ejecuta -Fetch)")
    }
}

# ---------------------------------------------------------------------------
# Paso 1: fetch
# ---------------------------------------------------------------------------
function Invoke-FetchStep {
    Write-Step ("1/3 Obtener Chromium " + $ChromiumVersion + " con depot_tools")
    if (-not (Test-Path -LiteralPath $WorkDir)) {
        New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
    }

    $depotTools = Join-Path $WorkDir "depot_tools"
    if (-not (Test-Path -LiteralPath (Join-Path $depotTools ".git"))) {
        Write-Info "clonando depot_tools (esto puede tardar unos minutos)"
        Invoke-Checked -Exe "git" -Arguments @("clone", "https://chromium.googlesource.com/chromium/tools/depot_tools.git", $depotTools) -Cwd $WorkDir
    }
    else {
        Write-Info ("depot_tools ya existe en " + $depotTools + " (no se actualiza automaticamente)")
    }

    $env:PATH = $depotTools + ";" + $env:PATH
    # Usar el Visual Studio instalado localmente (no descargar el toolchain interno de Google).
    $env:DEPOT_TOOLS_WIN_TOOLCHAIN = "0"
    $env:PYTHONDONTWRITEBYTECODE = "1"

    $chromiumDir = Join-Path $WorkDir "chromium"
    $srcDir = Join-Path $chromiumDir "src"

    if (-not (Test-Path -LiteralPath (Join-Path $srcDir ".git"))) {
        Write-Info "ejecutando fetch --nohooks chromium (descarga grande: decenas de GB)"
        Invoke-Checked -Exe "fetch" -Arguments @("--nohooks", "chromium") -Cwd $WorkDir
    }
    else {
        Write-Info ("fuente ya presente en " + $srcDir)
    }

    Write-Info ("fijando tag " + $ChromiumVersion)
    Invoke-Checked -Exe "git" -Arguments @("-C", $srcDir, "fetch", "origin", "tag", $ChromiumVersion) -Cwd $WorkDir
    Invoke-Checked -Exe "git" -Arguments @("-C", $srcDir, "checkout", "-f", ("refs/tags/" + $ChromiumVersion)) -Cwd $WorkDir
    Write-Info "gclient sync -D --with_branch_heads --with_tags (sincroniza DEPS y ejecuta hooks)"
    Invoke-Checked -Exe "gclient" -Arguments @("sync", "-D", "--with_branch_heads", "--with_tags") -Cwd $srcDir

    Assert-ChromiumVersion -SrcDir $srcDir
    Write-Ok "fuentes de Chromium 159.0.8154.112 listas"
}

# ---------------------------------------------------------------------------
# Paso 2: apply
# ---------------------------------------------------------------------------
function Invoke-ApplyStep {
    Write-Step "2/3 Podar binarios, aplicar parches de ungoogled y sustituir dominios"
    $srcDir = Join-Path $WorkDir "chromium\src"
    if (-not (Test-Path -LiteralPath (Join-Path $srcDir "chrome\VERSION"))) {
        Fail ("no existe el arbol de Chromium en " + $srcDir + "; ejecuta antes -Fetch")
    }
    Assert-ChromiumVersion -SrcDir $srcDir

    $py = Find-Python
    if (-not $py) { Fail "se requiere Python 3.8+ para las utilidades de ungoogled." }

    Write-Info "verificando el vendor (SHA-256 + series) antes de tocar el arbol"
    Invoke-PythonStep -Py $py -Arguments @($CheckVendor) -Cwd $RepoRoot

    $marker = Join-Path $srcDir ".kuruf-patched"
    if (Test-Path -LiteralPath $marker) {
        Write-Ok "el arbol ya tiene .kuruf-patched; se omite -Apply (usa un WorkDir limpio para reaplicar)"
        return
    }

    $cache = Join-Path $WorkDir "domsubcache.tar.gz"
    if (Test-Path -LiteralPath $cache) {
        Fail ("existe " + $cache + " pero no el marcador .kuruf-patched: el arbol puede estar a medio aplicar. Usa un WorkDir limpio (o revierte con utils/domain_substitution.py revert).")
    }

    $patch = Find-PatchBinary
    if (-not $patch) {
        Fail "no se encuentra GNU patch. Instala Git for Windows (usr\bin\patch.exe) o define la variable de entorno PATCH_BIN."
    }
    $env:PATCH_BIN = $patch
    Write-Ok ("GNU patch: " + $patch)

    $vendorRel = "chromium\upstream\ungoogled-chromium"
    $utilsDir = Join-Path $RepoRoot ($vendorRel + "\utils")

    Write-Info "prune_binaries.py (elimina binarios precompilados del arbol)"
    Invoke-PythonStep -Py $py -Arguments @((Join-Path $utilsDir "prune_binaries.py"), $srcDir, (Join-Path $RepoRoot ($vendorRel + "\pruning.list"))) -Cwd $RepoRoot

    Write-Info ("patches.py apply (107 parches de ungoogled-chromium " + $UpstreamTag + ")")
    Invoke-PythonStep -Py $py -Arguments @((Join-Path $utilsDir "patches.py"), "apply", $srcDir, (Join-Path $RepoRoot ($vendorRel + "\patches"))) -Cwd $RepoRoot

    Write-Info "domain_substitution.py apply"
    Invoke-PythonStep -Py $py -Arguments @(
        (Join-Path $utilsDir "domain_substitution.py"), "apply",
        "-r", (Join-Path $RepoRoot ($vendorRel + "\domain_regex.list")),
        "-f", (Join-Path $RepoRoot ($vendorRel + "\domain_substitution.list")),
        "-c", $cache,
        $srcDir
    ) -Cwd $RepoRoot

    $stamp = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    [System.IO.File]::WriteAllText($marker, ("ungoogled-chromium " + $UpstreamTag + " applied " + $stamp + [Environment]::NewLine), (New-Object System.Text.UTF8Encoding($false)))
    Write-Ok "parches y sustitucion de dominios aplicados"
}

# ---------------------------------------------------------------------------
# Paso 3: build
# ---------------------------------------------------------------------------
function Invoke-BuildStep {
    Write-Step ("3/3 args.gn + overlay + gn gen + autoninja (" + ($Target -join " ") + ")")
    $srcDir = Join-Path $WorkDir "chromium\src"
    if (-not (Test-Path -LiteralPath (Join-Path $srcDir "chrome\VERSION"))) {
        Fail ("no existe el arbol de Chromium en " + $srcDir + "; ejecuta antes -Fetch y -Apply")
    }
    Assert-ChromiumVersion -SrcDir $srcDir
    if (-not (Test-Path -LiteralPath (Join-Path $srcDir ".kuruf-patched"))) {
        Fail "el arbol no tiene .kuruf-patched; ejecuta antes -Apply"
    }

    $depotTools = Join-Path $WorkDir "depot_tools"
    if (-not (Test-Path -LiteralPath (Join-Path $depotTools ".git"))) {
        Fail ("no existe " + $depotTools + "; ejecuta antes -Fetch")
    }
    $env:PATH = $depotTools + ";" + $env:PATH
    $env:DEPOT_TOOLS_WIN_TOOLCHAIN = "0"

    $outDir = Join-Path $srcDir "out\kuruf"
    if (-not (Test-Path -LiteralPath $outDir)) {
        New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    }
    $argsGnDst = Join-Path $outDir "args.gn"
    Copy-Item -LiteralPath $ArgsGnSrc -Destination $argsGnDst -Force
    Write-Ok ("args.gn copiado a " + $argsGnDst + " (en Windows no se anexa args.linux.gn)")

    # Overlay de marca para empaquetado (no sobrescribe fuentes de Chromium).
    $stage = Join-Path $WorkDir "kuruf-overlay"
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    Copy-Item -LiteralPath $OverlaySrc -Destination $stage -Recurse -Force
    Copy-Item -LiteralPath $ArgsGnSrc -Destination (Join-Path $stage "args.gn") -Force
    Write-Ok ("overlay de marca copiado a " + $stage)

    $genArgs = @("gen", "out/kuruf")
    if ($FailOnUnusedArgs) { $genArgs += "--fail-on-unused-args" }
    Write-Info "gn gen out/kuruf"
    Invoke-Checked -Exe "gn" -Arguments $genArgs -Cwd $srcDir

    $targets = @()
    foreach ($t in $Target) {
        if ($t) {
            foreach ($piece in ($t -split "[,\s]+")) {
                if ($piece) { $targets += $piece }
            }
        }
    }
    if ($targets.Count -eq 0) { $targets = @("chrome") }
    $ninjaArgs = @("-C", "out/kuruf") + $targets
    Write-Info ("autoninja " + ($ninjaArgs -join " ") + "  (puede tardar horas; usa -j N si falta RAM)")
    Invoke-Checked -Exe "autoninja" -Arguments $ninjaArgs -Cwd $srcDir

    Write-Ok "build completado"
    Write-Info ("binario esperado (Windows): " + (Join-Path $outDir "chrome.exe"))
    Write-Info ("overlay para empaquetar en: " + $stage)
    Write-Info "Siguiente: instalar policies\policies-windows.reg.template (revisando antes) y lanzar chrome.exe con el proxy 127.0.0.1:8787."
}

# ---------------------------------------------------------------------------
# Principal
# ---------------------------------------------------------------------------
if ($All) {
    $Fetch = $true
    $Apply = $true
    $Build = $true
}

$anyStep = ($Fetch -or $Apply -or $Build)
if (-not $anyStep -and -not $Check) {
    Write-Host "Uso: scripts\build-chromium.ps1 [-WorkDir DIR] (-Fetch|-Apply|-Build|-All) [-Target chrome[,chromedriver]] [-Check] [-FailOnUnusedArgs]" -ForegroundColor Yellow
    Write-Host "Ejemplos:"
    Write-Host "  scripts\build-chromium.ps1 -Check"
    Write-Host "  scripts\build-chromium.ps1 -WorkDir D:\kuruf-build -All"
    Write-Host "  scripts\build-chromium.ps1 -WorkDir D:\kuruf-build -Build -Target chrome,chromedriver"
    Write-Host "Nota: este script NO se ha ejecutado de principio a fin en el entorno de desarrollo (sin Visual Studio ni ~100 GB); solo se ha validado su sintaxis."
    exit 2
}

if ($Check -or $anyStep) {
    Test-Requirements
}

if ($Check -and -not $anyStep) {
    Write-Host ""
    Write-Host "Comprobacion de requisitos finalizada (no se ha modificado nada)." -ForegroundColor Cyan
    exit 0
}

$done = @()
if ($Fetch) { Invoke-FetchStep; $done += "Fetch" }
if ($Apply) { Invoke-ApplyStep; $done += "Apply" }
if ($Build) { Invoke-BuildStep; $done += "Build" }

Write-Host ""
Write-Host ("Hecho: pasos ejecutados -> " + ($done -join ", ")) -ForegroundColor Cyan
exit 0
