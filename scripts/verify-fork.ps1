# SPDX-License-Identifier: GPL-3.0-or-later
<#
.SYNOPSIS
    Verificacion offline de la capa Chromium de Kuruf (envoltorio PowerShell).

.DESCRIPTION
    Ejecuta scripts/verify-fork.py con el primer Python 3.8+ disponible
    (python, python3 o py -3). Si se pasa -Gn, tambien valida la sintaxis de
    args.gn con `gn format --stdin`.

    Comprueba: checksums SHA-256, series y tag de los vendors
    ungoogled-chromium y ungoogled-chromium-windows, flags GN verificados en
    args.gn/args.linux.gn (incluido branding_path_*), overlay de marca (iconos,
    BRANDING, .desktop, politicas JSON, directorio branding/), scripts de build
    (cabeceras, args.gn -> out/*/args.gn, args.linux.gn, target_os/target_cpu
    cruzados, apply-branding.py antes de gn gen), sintaxis de .py/.sh/.ps1 y
    docs/CHROMIUM_FORK.md.

.PARAMETER Gn
    Ruta opcional a un binario gn para validar la sintaxis de args.gn.

.PARAMETER NoDocs
    No exigir docs/CHROMIUM_FORK.md (util en arboles de trabajo tempranos).

.PARAMETER Quiet
    Mostrar solo errores y el resumen.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-fork.ps1

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-fork.ps1 -Gn C:\tools\gn.exe
#>
[CmdletBinding()]
param(
    [string]$Gn = "",
    [switch]$NoDocs,
    [switch]$Quiet
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$checker = Join-Path $scriptDir "verify-fork.py"
if (-not (Test-Path -LiteralPath $checker)) {
    Write-Host ("ERROR: no se encuentra " + $checker) -ForegroundColor Red
    exit 1
}

function Find-Py {
    $candidates = New-Object System.Collections.ArrayList
    if (Get-Command python -ErrorAction SilentlyContinue) { [void]$candidates.Add(@("python")) }
    if (Get-Command python3 -ErrorAction SilentlyContinue) { [void]$candidates.Add(@("python3")) }
    if (Get-Command py -ErrorAction SilentlyContinue) { [void]$candidates.Add(@("py", "-3")) }
    foreach ($cand in $candidates) {
        $exe = $cand[0]
        $prefix = @()
        if ($cand.Count -gt 1) { $prefix = $cand[1..($cand.Count - 1)] }
        $probe = @($prefix) + @("-c", "import sys; raise SystemExit(0 if sys.version_info >= (3, 8) else 1)")
        try {
            & $exe @probe 2>$null
        }
        catch {
            continue
        }
        if ($LASTEXITCODE -eq 0) {
            return @{ Exe = $exe; Prefix = $prefix }
        }
    }
    return $null
}

$py = Find-Py
if (-not $py) {
    Write-Host "ERROR: se requiere Python 3.8+ (python, python3 o py -3) para ejecutar verify-fork.py." -ForegroundColor Red
    exit 1
}

$forward = @()
if ($Gn) { $forward += @("--gn", $Gn) }
if ($NoDocs) { $forward += "--no-docs" }
if ($Quiet) { $forward += "--quiet" }

$all = @($py.Prefix) + @($checker) + $forward
& $py.Exe @all
exit $LASTEXITCODE
