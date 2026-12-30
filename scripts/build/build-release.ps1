<#
.SYNOPSIS
    Script oficial de lanzamiento de Release para Synapse (Rust + GPUI).
#>

[CmdletBinding()]
param(
    [string]$Version,
    [string]$ReleaseNotes,
    [switch]$LocalOnly,
    [switch]$SkipBuild,
    [switch]$SkipAuroraUpload
)

$ErrorActionPreference = "Stop"

$root = if (Test-Path (Join-Path $PSScriptRoot "Cargo.toml")) {
    $PSScriptRoot
} elseif (Test-Path (Join-Path $PSScriptRoot "..\Cargo.toml")) {
    (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
} else {
    (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
}

$releaseDir = Join-Path $root "release"

function Get-FileSha256 {
    param([Parameter(Mandatory = $true)][string]$Path)
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $sha = [System.Security.Cryptography.SHA256]::Create()
        try {
            return ([System.BitConverter]::ToString($sha.ComputeHash($stream))).Replace("-", "")
        } finally { $sha.Dispose() }
    } finally { $stream.Dispose() }
}

if (-not $Version) {
    $toml = Get-Content (Join-Path $root "Cargo.toml") -Raw -Encoding UTF8
    $m = [regex]::Match($toml, '(?m)^version\s*=\s*"([^"]+)"')
    $Version = if ($m.Success) { $m.Groups[1].Value } else { "2.0.0" }
}

Write-Host ""
Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host "  ⚡ Synapse — Official Release Pipeline v$Version (GPUI)     " -ForegroundColor Cyan
Write-Host "═══════════════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host ""

if (-not $SkipBuild) {
    Set-Location $root
    Write-Host "[1/2] Compilando ejecutable e instalador oficial de Windows..." -ForegroundColor Yellow
    & "$root\scripts\packaging\Build-Installer.ps1"
    if ($LASTEXITCODE -ne 0) { throw "La compilación de escritorio falló con código $LASTEXITCODE" }
} else {
    Write-Host "[1/2] Compilación omitida (-SkipBuild)..." -ForegroundColor DarkGray
}

if (-not (Test-Path $releaseDir)) {
    New-Item -ItemType Directory -Force -Path $releaseDir | Out-Null
}

$installerTarget = Join-Path $releaseDir "Synapse-Setup-$Version.exe"
if (-not (Test-Path -LiteralPath $installerTarget)) {
    throw "No se encontró el instalador Inno: $installerTarget"
}

Write-Host "[2/2] Generando sumas de verificación criptográficas SHA-256..." -ForegroundColor Yellow
$hashFile = Join-Path $releaseDir "SHA256SUMS.txt"
if (Test-Path $hashFile) { Remove-Item $hashFile -Force }

$artifactsToHash = @($installerTarget)
$apkTarget = Join-Path $releaseDir "Synapse-$Version.apk"
if (Test-Path -LiteralPath $apkTarget) {
    $artifactsToHash += $apkTarget
}

$hashLines = foreach ($artifact in $artifactsToHash) {
    $h = Get-FileSha256 -Path $artifact
    "$h  $([System.IO.Path]::GetFileName($artifact))"
}
[System.IO.File]::WriteAllText($hashFile, (($hashLines -join "`n") + "`n"), [System.Text.UTF8Encoding]::new($false))

$workspaceRoot = Split-Path -Parent $root
$releasesGlobalDir = Join-Path $workspaceRoot '12. Releases\Synapse'
if (Test-Path -LiteralPath $releasesGlobalDir) {
    foreach ($artifact in $artifactsToHash) {
        Copy-Item -LiteralPath $artifact -Destination (Join-Path $releasesGlobalDir (Split-Path $artifact -Leaf)) -Force
    }
    Copy-Item -LiteralPath $hashFile -Destination (Join-Path $releasesGlobalDir (Split-Path $hashFile -Leaf)) -Force
}

if ($LocalOnly) {
    Write-Host ""
    Write-Host "✅ Empaquetado local completado (-LocalOnly)." -ForegroundColor Green
    exit 0
}

Write-Host "✅ Artefactos preparados en $releaseDir." -ForegroundColor Green
