# SPDX-License-Identifier: GPL-3.0-or-later
<#
.SYNOPSIS
  Kit Kürüf para LibreWolf (motor Firefox/Gecko) en Windows.

.DESCRIPTION
  Deja un navegador Kürüf funcionando SIN compilar ningún motor:
    1. Descarga LibreWolf portable (versión fijada, SHA-256 verificado).
    2. Arranca el portero de Kürüf (kuruf proxy) si no está activo y confía en
       su CA local (certificado raíz del almacén del usuario) para HTTPS.
    3. Crea un perfil de LibreWolf con la UI/marca Kürüf: tema (userChrome.css),
       nueva pestaña (userContent.css + política), página de inicio local con
       accesos y tarjeta de estadísticas, búsqueda DuckDuckGo, sin cuentas ni
       telemetría, y el proxy del portero fijado por política (policies.json).
    4. Abre LibreWolf con ese perfil (y kuruf-ui si está compilado).

.PARAMETER DataDir
  Directorio de datos de Kürüf. Por defecto: $env:KURUF_DATA_DIR o %APPDATA%\Kuruf.

.PARAMETER Version
  Versión de LibreWolf portable (por defecto 162.0.1-1).

.PARAMETER Listen
  Dirección del portero (por defecto 127.0.0.1:8787).

.PARAMETER Url
  URL opcional que abrir al arrancar.

.PARAMETER SkipDownload
  No descarga LibreWolf (debe existir ya en <DataDir>\engine).

.PARAMETER SkipCaInstall
  No instala el CA en el almacén del usuario (solo para pruebas).

.PARAMETER NoLaunch
  Configura todo pero no abre el navegador (pruebas / CI).

.PARAMETER NoProxy
  No arranca ni configura el portero (solo UI y marca).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\kuruf-gecko.ps1
#>
[CmdletBinding()]
param(
    [string]$DataDir = "",
    [string]$Version = "162.0.1-1",
    [string]$Listen = "127.0.0.1:8787",
    [string]$Url = "",
    [switch]$SkipDownload,
    [switch]$SkipCaInstall,
    [switch]$NoLaunch,
    [switch]$NoProxy
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

if (-not $DataDir) {
    if ($env:KURUF_DATA_DIR) { $DataDir = $env:KURUF_DATA_DIR }
    else { $DataDir = Join-Path $env:APPDATA "Kuruf" }
}
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
$DataDir = (Resolve-Path $DataDir).Path

function Write-Step([string]$msg) { Write-Host "==> $msg" -ForegroundColor Cyan }
function Write-Warn([string]$msg) { Write-Host "aviso: $msg" -ForegroundColor Yellow }

# SHA-256 fijados de los binarios oficiales de LibreWolf (portable Windows x86_64).
$PinnedSha = @{
    "162.0.1-1" = "3ca1bfc67e3dcc41852f99f8f7886d50e6463981d96574d0c7dce2882d704e2d"
}

# ---------------------------------------------------------------------------
# 1. Motor: LibreWolf portable
# ---------------------------------------------------------------------------
$engineBase = Join-Path $DataDir "engine"
$extractedDir = Join-Path $engineBase "librewolf-$Version"
$appDir = Join-Path $extractedDir "LibreWolf"
$exe = Join-Path $appDir "librewolf.exe"
$zipPath = Join-Path $engineBase "librewolf-$Version-windows-x86_64-portable.zip"

if (-not (Test-Path $exe)) {
    if ($SkipDownload) { throw "No existe $exe y se indicó -SkipDownload." }
    $url = "https://dl.librewolf.net/librewolf/$Version/librewolf-$Version-windows-x86_64-portable.zip"
    Write-Step "Descargando LibreWolf $Version portable (~167 MB)…"
    New-Item -ItemType Directory -Force -Path $engineBase | Out-Null
    & curl.exe -fL --retry 3 --max-time 900 -o $zipPath $url
    if ($LASTEXITCODE -ne 0) { throw "Falló la descarga de $url" }
    $hash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($PinnedSha.ContainsKey($Version)) {
        if ($hash -ne $PinnedSha[$Version]) {
            throw "SHA-256 de LibreWolf no coincide (esperado $($PinnedSha[$Version]), obtenido $hash)."
        }
        Write-Host "    SHA-256 verificado."
    } else {
        Write-Warn "Versión $Version no fijada en el script; no se verifica SHA-256."
    }
    Write-Step "Extrayendo LibreWolf…"
    Expand-Archive -Path $zipPath -DestinationPath $engineBase -Force
    if (-not (Test-Path $exe)) { throw "No se encontró $exe tras extraer." }
} else {
    Write-Host "Motor LibreWolf: $exe"
}

# ---------------------------------------------------------------------------
# 2. Portero de Kürüf (kuruf proxy) y CA local
# ---------------------------------------------------------------------------
$listenHost = ($Listen -split ":")[0]
$listenPort = [int](($Listen -split ":")[1])
$caPem = Join-Path $DataDir "ca\ca.pem"

function Test-PortOpen([string]$TargetHost, [int]$Port) {
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $iar = $client.BeginConnect($TargetHost, $Port, $null, $null)
        if ($iar.AsyncWaitHandle.WaitOne(350) -and $client.Connected) {
            $client.EndConnect($iar)
            return $true
        }
        return $false
    } catch {
        return $false
    } finally {
        $client.Close()
    }
}

if (-not $NoProxy) {
    if (-not (Test-PortOpen $listenHost $listenPort)) {
        $candidates = @(
            (Join-Path $RepoRoot "target\release\kuruf.exe"),
            (Join-Path $RepoRoot "target\debug\kuruf.exe")
        )
        $kuruf = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
        if (-not $kuruf) {
            $cmd = Get-Command kuruf.exe -ErrorAction SilentlyContinue
            if ($cmd) { $kuruf = $cmd.Source }
        }
        if (-not $kuruf) {
            throw "No hay portero escuchando en $Listen y no encontré kuruf.exe. Compila con 'cargo build --release -p kuruf-cli' o usa -NoProxy."
        }
        Write-Step "Arrancando el portero de Kürüf (kuruf proxy --listen $Listen)…"
        $logDir = Join-Path $DataDir "logs"
        New-Item -ItemType Directory -Force -Path $logDir | Out-Null
        # El portero debe usar el mismo directorio de datos (listas, config, CA).
        $env:KURUF_DATA_DIR = $DataDir
        Start-Process -FilePath $kuruf -ArgumentList "proxy --listen $Listen" -WindowStyle Hidden `
            -RedirectStandardOutput (Join-Path $logDir "proxy.out.log") `
            -RedirectStandardError (Join-Path $logDir "proxy.err.log") | Out-Null
        $opened = $false
        for ($i = 0; $i -lt 60; $i++) {
            if (Test-PortOpen $listenHost $listenPort) { $opened = $true; break }
            Start-Sleep -Milliseconds 500
        }
        if (-not $opened) {
            throw "El portero no abrió $Listen en 30 s. Revisa $logDir\proxy.err.log"
        }
        Write-Host "    Portero activo."
    } else {
        Write-Host "Portero de Kürüf ya activo en $Listen."
    }

    if (-not $SkipCaInstall) {
        if (Test-Path $caPem) {
            Write-Step "Instalando el CA local de Kürüf en tu almacén de usuario (acepta el aviso de Windows si aparece)…"
            & certutil.exe -user -addstore -f Root $caPem | Out-Null
            if ($LASTEXITCODE -ne 0) {
                Write-Warn "certutil devolvió ${LASTEXITCODE}: HTTPS podría fallar hasta instalar $caPem a mano."
            }
        } else {
            Write-Warn "Todavía no existe $caPem; ejecuta el portero una vez y repite."
        }
    }
}

# ---------------------------------------------------------------------------
# 3. Perfil con la UI y la marca Kürüf
# ---------------------------------------------------------------------------
$geckoDir = Join-Path $RepoRoot "gecko"
$profileDir = Join-Path $DataDir "profile-gecko"
$chromeDir = Join-Path $profileDir "chrome"
New-Item -ItemType Directory -Force -Path $chromeDir | Out-Null
Copy-Item (Join-Path $geckoDir "chrome\userChrome.css") (Join-Path $chromeDir "userChrome.css") -Force
Copy-Item (Join-Path $geckoDir "chrome\userContent.css") (Join-Path $chromeDir "userContent.css") -Force
Copy-Item (Join-Path $geckoDir "user.js") (Join-Path $profileDir "user.js") -Force

$homeDir = Join-Path $DataDir "gecko-home"
New-Item -ItemType Directory -Force -Path $homeDir | Out-Null
Copy-Item (Join-Path $geckoDir "home\index.html") (Join-Path $homeDir "index.html") -Force
$homeUri = (New-Object System.Uri((Join-Path $homeDir "index.html"))).AbsoluteUri

Write-Step "Aplicando políticas de Kürüf (proxy, búsqueda, privacidad, UI)…"
$policiesPath = Join-Path $appDir "distribution\policies.json"
$backupPath = Join-Path $appDir "distribution\policies.librewolf.json"
if ((Test-Path $policiesPath) -and (-not (Test-Path $backupPath))) {
    Copy-Item $policiesPath $backupPath -Force
}
if (Test-Path $backupPath) {
    $jsonRoot = Get-Content -Raw -Encoding UTF8 $backupPath | ConvertFrom-Json
} else {
    $jsonRoot = New-Object psobject
}
if (-not $jsonRoot.PSObject.Properties["policies"]) {
    $jsonRoot | Add-Member -NotePropertyName "policies" -NotePropertyValue (New-Object psobject)
}
$pol = $jsonRoot.policies

# 3.1 Proxy del portero (fijado por política para que LibreWolf lo use siempre)
if (-not $NoProxy) {
    $proxyObj = New-Object psobject
    $proxyObj | Add-Member -NotePropertyName "Mode" -NotePropertyValue "fixed_servers"
    $proxyObj | Add-Member -NotePropertyName "Server" -NotePropertyValue "http://$Listen"
    $proxyObj | Add-Member -NotePropertyName "Locked" -NotePropertyValue $true
    $pol | Add-Member -NotePropertyName "Proxy" -NotePropertyValue $proxyObj -Force
}

# 3.2 Preferencias de Kürüf / privacidad / marca
$prefs = New-Object psobject
$prefMap = [ordered]@{
    "toolkit.legacyUserProfileCustomizations.stylesheets"  = $true
    "security.enterprise_roots.enabled"                    = $true
    "browser.startup.homepage"                             = $homeUri
    "browser.startup.page"                                 = 1
    "browser.newtabpage.enabled"                           = $true
    "browser.search.suggest.enabled"                       = $false
    "browser.urlbar.suggest.searches"                      = $false
    "browser.urlbar.suggest.topsites"                      = $false
    "browser.newtabpage.activity-stream.showSponsored"     = $false
    "browser.newtabpage.activity-stream.showSponsoredTopSites" = $false
    "browser.newtabpage.activity-stream.feeds.section.topstories" = $false
    "browser.newtabpage.activity-stream.showWeather"       = $false
    "identity.fxaccounts.enabled"                          = $false
    "browser.accounts.enabled"                             = $false
    "privacy.globalprivacycontrol.enabled"                 = $true
    "privacy.globalprivacycontrol.functionality.enabled"   = $true
    "browser.aboutwelcome.enabled"                         = $false
    "browser.shell.checkDefaultBrowser"                    = $false
}
foreach ($kv in $prefMap.GetEnumerator()) {
    $prefs | Add-Member -NotePropertyName $kv.Key -NotePropertyValue $kv.Value -Force
}
$pol | Add-Member -NotePropertyName "Preferences" -NotePropertyValue $prefs -Force

# 3.3 Página de inicio local de Kürüf
$hp = New-Object psobject
$hp | Add-Member -NotePropertyName "URL" -NotePropertyValue $homeUri
$hp | Add-Member -NotePropertyName "StartPage" -NotePropertyValue "homepage"
$pol | Add-Member -NotePropertyName "Homepage" -NotePropertyValue $hp -Force

# 3.4 Buscador por defecto: DuckDuckGo (sin Google)
$se = New-Object psobject
$se | Add-Member -NotePropertyName "Default" -NotePropertyValue "DuckDuckGo"
$se | Add-Member -NotePropertyName "Remove" -NotePropertyValue @("Google", "Bing")
$pol | Add-Member -NotePropertyName "SearchEngines" -NotePropertyValue $se -Force

# 3.5 Sin Pocket ni cuentas Firefox (por si la versión de LibreWolf no lo trae)
$pol | Add-Member -NotePropertyName "DisablePocket" -NotePropertyValue $true -Force
$pol | Add-Member -NotePropertyName "DisableFirefoxAccounts" -NotePropertyValue $true -Force

# 3.6 Nueva pestaña con accesos (top sites) locales, sin patrocinados
$fhProp = $pol.PSObject.Properties["FirefoxHome"]
if ($fhProp -and $fhProp.Value) {
    $fhProp.Value | Add-Member -NotePropertyName "TopSites" -NotePropertyValue $true -Force
    $fhProp.Value | Add-Member -NotePropertyName "SponsoredTopSites" -NotePropertyValue $false -Force
    $fhProp.Value | Add-Member -NotePropertyName "SponsoredStories" -NotePropertyValue $false -Force
    $fhProp.Value | Add-Member -NotePropertyName "Stories" -NotePropertyValue $false -Force
} else {
    $fhObj = New-Object psobject
    $fhObj | Add-Member -NotePropertyName "TopSites" -NotePropertyValue $true
    $fhObj | Add-Member -NotePropertyName "SponsoredTopSites" -NotePropertyValue $false
    $pol | Add-Member -NotePropertyName "FirefoxHome" -NotePropertyValue $fhObj -Force
}

$json = $jsonRoot | ConvertTo-Json -Depth 14
[System.IO.File]::WriteAllText($policiesPath, $json, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "    Perfil Kürüf: $profileDir"
Write-Host "    Página de inicio: $homeUri"

# ---------------------------------------------------------------------------
# 4. Lanzar
# ---------------------------------------------------------------------------
if ($NoLaunch) {
    Write-Step "Configuración lista (NoLaunch). No se abre el navegador."
    exit 0
}

Write-Step "Abriendo Kürüf (LibreWolf)…"
$argLine = "-profile `"$profileDir`" -no-remote"
if ($Url) { $argLine += " `"$Url`"" }
Start-Process -FilePath $exe -ArgumentList $argLine | Out-Null

$uiExe = @(
    (Join-Path $RepoRoot "target\release\kuruf-ui.exe"),
    (Join-Path $RepoRoot "target\debug\kuruf-ui.exe")
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($uiExe) {
    Start-Process -FilePath $uiExe | Out-Null
    Write-Host "    Panel de Kürüf (kuruf-ui) abierto."
} else {
    Write-Host "    (Opcional) Compila kuruf-ui para el panel del escudo: cargo build --release -p kuruf-ui"
}
Write-Host ""
Write-Host "Kürüf Gecko listo. Motor: LibreWolf $Version · Tema: gecko/chrome · Portero: http://$Listen"
