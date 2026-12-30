<#
.SYNOPSIS
    Instala o desinstala el servicio de Windows SynapsePreLogin para ver y controlar
    la pantalla de bloqueo / inicio de sesión de Windows desde el teléfono (USB y Wi-Fi)
    incluso antes de ingresar tu contraseña.
#>
[CmdletBinding()]
param(
    [switch]$Uninstall,
    [string]$SynapseExe,
    [string]$FfmpegPath,
    [string]$AdbPath,
    [string]$AndroidUserHome
)

$ErrorActionPreference = "Stop"

$serviceName = "SynapsePreLogin"
$displayName = "Synapse — Monitor previo al inicio de sesión"
$configDir = "C:\ProgramData\Biglex\Synapse"
$configPath = Join-Path $configDir "prelogin.json"

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

# Capturar rutas del usuario ACTUAL antes de elevar a Administrador (si cambia el perfil).
if (-not $SynapseExe) {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "Programs\Aurora Synapse\synapse.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs\Synapse\synapse.exe")
    )
    $SynapseExe = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $FfmpegPath) {
    $ffCandidates = @(
        (Join-Path $env:LOCALAPPDATA "Programs\Prisma\ffmpeg\ffmpeg.exe"),
        "C:\Program Files\Krita (x64)\bin\ffmpeg.exe"
    )
    $FfmpegPath = $ffCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $FfmpegPath) {
        $cmd = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
        if ($cmd) { $FfmpegPath = $cmd.Source }
    }
}
if (-not $AdbPath) {
    $adbCandidates = @(
        (Join-Path $env:LOCALAPPDATA "Android\Sdk\platform-tools\adb.exe")
    )
    $AdbPath = $adbCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $AdbPath) {
        $cmd = Get-Command adb.exe -ErrorAction SilentlyContinue
        if ($cmd) { $AdbPath = $cmd.Source }
    }
}
if (-not $AndroidUserHome) {
    $candidateAndroid = Join-Path $env:USERPROFILE ".android"
    if (Test-Path $candidateAndroid) {
        $AndroidUserHome = $candidateAndroid
    }
}

if (-not (Test-IsAdmin)) {
    $argList = @(
        "-NoProfile",
        "-ExecutionPolicy", "Bypass",
        "-File", "`"$PSCommandPath`""
    )
    if ($Uninstall) { $argList += "-Uninstall" }
    if ($SynapseExe) { $argList += @("-SynapseExe", "`"$SynapseExe`"") }
    if ($FfmpegPath) { $argList += @("-FfmpegPath", "`"$FfmpegPath`"") }
    if ($AdbPath) { $argList += @("-AdbPath", "`"$AdbPath`"") }
    if ($AndroidUserHome) { $argList += @("-AndroidUserHome", "`"$AndroidUserHome`"") }

    $proc = Start-Process -FilePath "powershell.exe" -ArgumentList $argList -Verb RunAs -Wait -PassThru
    exit $proc.ExitCode
}

if ($Uninstall) {
    Write-Host "Deteniendo y eliminando servicio $serviceName..." -ForegroundColor Yellow
    & sc.exe stop $serviceName 2>$null | Out-Null
    Start-Sleep -Milliseconds 700
    & sc.exe delete $serviceName 2>$null | Out-Null
    Remove-NetFirewallRule -DisplayName "Synapse Pre-Login Monitor (TCP 49297)" -ErrorAction SilentlyContinue
    Remove-NetFirewallRule -DisplayName "Synapse Pre-Login Discovery (UDP 49289)" -ErrorAction SilentlyContinue
    Write-Host "Servicio $serviceName desinstalado." -ForegroundColor Green
    exit 0
}

if (-not $SynapseExe -or -not (Test-Path -LiteralPath $SynapseExe)) {
    throw "No se encontró synapse.exe. Instala Synapse primero."
}

New-Item -ItemType Directory -Force -Path $configDir | Out-Null
$cfgObj = [ordered]@{
    ffmpeg_path       = $FfmpegPath
    adb_path          = $AdbPath
    android_user_home = $AndroidUserHome
    fps               = 60
    bit_rate_mbps     = 24
}
$json = $cfgObj | ConvertTo-Json -Depth 3
[System.IO.File]::WriteAllText($configPath, $json, [System.Text.UTF8Encoding]::new($false))
Write-Host "Configuración pre-login guardada en $configPath" -ForegroundColor Cyan

# Reglas de Firewall de Windows para que Wi-Fi y descubrimiento funcionen antes del login.
if (-not (Get-NetFirewallRule -DisplayName "Synapse Pre-Login Monitor (TCP 49297)" -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -DisplayName "Synapse Pre-Login Monitor (TCP 49297)" `
        -Direction Inbound -Protocol TCP -LocalPort 49297 -Action Allow -Profile Private,Domain | Out-Null
}
if (-not (Get-NetFirewallRule -DisplayName "Synapse Pre-Login Discovery (UDP 49289)" -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -DisplayName "Synapse Pre-Login Discovery (UDP 49289)" `
        -Direction Inbound -Protocol UDP -LocalPort 49289 -Action Allow -Profile Private,Domain | Out-Null
}

# Reemplazar servicio si ya existía para actualizar la ruta del binario.
$existing = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
if ($existing) {
    & sc.exe stop $serviceName 2>$null | Out-Null
    Start-Sleep -Milliseconds 800
    & sc.exe delete $serviceName 2>$null | Out-Null
    Start-Sleep -Milliseconds 800
}

$binPath = "`"$SynapseExe`" --prelogin-service"
& sc.exe create $serviceName binPath= $binPath start= auto DisplayName= $displayName | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "No se pudo registrar el servicio $serviceName (sc.exe exit $LASTEXITCODE)."
}
& sc.exe description $serviceName "Permite proyectar y controlar la pantalla de inicio de sesión de Windows en tu teléfono por USB o Wi-Fi antes de ingresar tu contraseña." | Out-Null
& sc.exe failure $serviceName reset= 86400 actions= restart/3000/restart/5000/restart/10000 | Out-Null
& sc.exe start $serviceName | Out-Null

Write-Host "✅ Servicio $serviceName instalado e iniciado correctamente." -ForegroundColor Green
exit 0
