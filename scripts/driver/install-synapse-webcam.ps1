<#
.SYNOPSIS
    Instala y registra el driver ligero de cámara virtual para Synapse (Unity Video Capture, DirectShow x64).
.DESCRIPTION
    Registra `UnityCaptureFilter64.dll` (código abierto MIT, memoria compartida `UnityCapture_Video0`)
    para que cualquier aplicación de Windows (Zoom, Teams, Discord, OBS, navegadores) reconozca la cámara
    del teléfono transmitida por Synapse PC.
    Si ya colocaste `UnityCaptureFilter64.dll` en `scripts\driver\webcam\`, funciona 100 % offline.
#>

[CmdletBinding()]
param(
    [string]$DriverDir,
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "Solicitando permisos de Administrador para configurar la cámara virtual Synapse..." -ForegroundColor Yellow
    $argList = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    if ($DriverDir) { $argList += " -DriverDir `"$DriverDir`"" }
    if ($Uninstall) { $argList += " -Uninstall" }
    Start-Process powershell -Verb RunAs -ArgumentList $argList -Wait
    exit $LASTEXITCODE
}

if (-not $DriverDir) {
    $DriverDir = Join-Path $PSScriptRoot "webcam"
}

$installDir = Join-Path $env:ProgramFiles "SynapseVirtualCamera"
$targetDll = Join-Path $installDir "UnityCaptureFilter64.dll"

if ($Uninstall) {
    if (Test-Path $targetDll) {
        & regsvr32.exe /s /u $targetDll
        Remove-Item -LiteralPath $installDir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "Cámara virtual Synapse desinstalada." -ForegroundColor Yellow
    } else {
        Write-Host "No se encontró ninguna instalación previa de cámara virtual Synapse." -ForegroundColor Gray
    }
    exit 0
}

New-Item -ItemType Directory -Path $DriverDir -Force | Out-Null
New-Item -ItemType Directory -Path $installDir -Force | Out-Null

$sourceDll = Join-Path $DriverDir "UnityCaptureFilter64.dll"
if (-not (Test-Path $sourceDll)) {
    $zipUrl = "https://github.com/schellingb/UnityCapture/archive/refs/heads/master.zip"
    $zipPath = Join-Path $env:TEMP "Synapse-UnityCapture.zip"
    $extractDir = Join-Path $env:TEMP "Synapse-UnityCapture-Extract"
    Write-Host "Descargando filtro DirectShow ligero (Unity Video Capture, licencia MIT)..." -ForegroundColor Cyan
    Invoke-WebRequest -Uri $zipUrl -OutFile $zipPath -UseBasicParsing -TimeoutSec 60
    if (Test-Path $extractDir) {
        Remove-Item -LiteralPath $extractDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force
    $found = Get-ChildItem -Path $extractDir -Recurse -Filter "UnityCaptureFilter64.dll" -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $found) {
        throw "No se encontró UnityCaptureFilter64.dll en el paquete descargado."
    }
    Copy-Item -LiteralPath $found.FullName -Destination $sourceDll -Force
    Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $extractDir -Recurse -Force -ErrorAction SilentlyContinue
}

Copy-Item -LiteralPath $sourceDll -Destination $targetDll -Force
Write-Host "Registrando filtro de cámara virtual en Windows (regsvr32)..." -ForegroundColor Cyan
$proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList "/s", "`"$targetDll`"" -PassThru -Wait
if ($proc.ExitCode -ne 0) {
    throw "regsvr32 devolvió código $($proc.ExitCode)."
}

# Personalizar el nombre visible en aplicaciones DirectShow/Media Foundation cuando el registro lo permite.
$friendlyPaths = @(
    "HKLM:\SOFTWARE\Classes\CLSID\{860BB310-5D01-11d0-BD3B-00A0C911CE86}\Instance\{5C2CD55C-92AD-4999-8666-912BD3E70010}"
)
foreach ($regPath in $friendlyPaths) {
    if (Test-Path $regPath) {
        Set-ItemProperty -Path $regPath -Name "FriendlyName" -Value "Synapse Camera" -ErrorAction SilentlyContinue
    }
}

Write-Host ""
Write-Host "Listo: cámara virtual «Synapse Camera» registrada correctamente." -ForegroundColor Green
Write-Host "Ya puedes elegir «Synapse Camera» (o «Unity Video Capture») en Zoom, Teams, Discord, OBS o navegador." -ForegroundColor Cyan
