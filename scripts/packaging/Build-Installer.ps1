<#
.SYNOPSIS
    Compila el instalador de Windows (Inno Setup, plantilla Biglex Modern 2.0)
    de Synapse (Rust + GPUI).

.DESCRIPTION
    Flujo completo:
      1. Compila la app con cargo build --release.
      2. Comprueba que el ejecutable compilado NO sea mas viejo que el codigo
         fuente ni los recursos incrustados.
      3. Regenera packaging\windows\version.iss con la version real de Cargo.toml.
      4. Compila setup.iss con ISCC.exe.
#>
[CmdletBinding()]
param(
    [switch]$SkipAppBuild,
    [switch]$ForceStale,
    [string]$IsccPath = ''
)

$ErrorActionPreference = 'Stop'

$root    = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$exePath = Join-Path $root 'target\release\synapse.exe'

function Write-Step([string]$Message) {
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Write-Fail([string]$Message) {
    Write-Host "ERROR: $Message" -ForegroundColor Red
    exit 1
}

function Get-CargoVersion([string]$RepoRoot) {
    $toml = Get-Content (Join-Path $RepoRoot 'Cargo.toml') -Raw -Encoding UTF8
    $m = [regex]::Match($toml, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $m.Success) { Write-Fail 'No se pudo leer la version de Cargo.toml' }
    return $m.Groups[1].Value
}

function Get-NewestWriteTime {
    param([string[]]$Paths)
    $newest = $null
    $newestPath = $null
    foreach ($path in $Paths) {
        if (-not (Test-Path -LiteralPath $path)) { continue }
        $item = if (Test-Path -LiteralPath $path -PathType Container) {
            Get-ChildItem -LiteralPath $path -Recurse -File -Force -ErrorAction SilentlyContinue |
                Sort-Object LastWriteTime -Descending | Select-Object -First 1
        } else {
            Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        }
        if ($item -and (-not $newest -or $item.LastWriteTime -gt $newest)) {
            $newest = $item.LastWriteTime
            $newestPath = $item.FullName
        }
    }
    return [pscustomobject]@{ Time = $newest; Path = $newestPath }
}

function Assert-BinaryFresh {
    param([string]$Exe, [switch]$Force)
    if (-not (Test-Path -LiteralPath $Exe)) {
        Write-Fail "No se encontro el ejecutable compilado: $Exe`n  Compila la app sin -SkipAppBuild."
    }
    $exeItem = Get-Item -LiteralPath $Exe
    $watch = @(
        (Join-Path $root 'src'),
        (Join-Path $root 'assets'),
        (Join-Path $root 'Cargo.toml'),
        (Join-Path $root 'build.rs'),
        (Join-Path $root 'app.rc')
    )
    $newest = Get-NewestWriteTime -Paths $watch
    if (-not $newest.Time) { return }
    if ($exeItem.LastWriteTime -ge $newest.Time) {
        Write-Step "Ejecutable al dia: $($exeItem.LastWriteTime.ToString('dd/MM HH:mm:ss'))"
        return
    }
    $rel = if ($newest.Path) { $newest.Path.Substring($root.Length).TrimStart('\') } else { '(desconocido)' }
    if ($Force) {
        Write-Host "AVISO: se empaqueta un binario OBSOLETO por -ForceStale." -ForegroundColor Yellow
        Write-Host "       exe $($exeItem.LastWriteTime.ToString('dd/MM HH:mm:ss')) < fuente $($newest.Time.ToString('dd/MM HH:mm:ss')) $rel" -ForegroundColor Yellow
        return
    }
    Write-Fail ("El ejecutable es MAS VIEJO que el codigo fuente:`n" +
                "  ejecutable : $($exeItem.LastWriteTime.ToString('dd/MM HH:mm:ss'))  $Exe`n" +
                "  fuente     : $($newest.Time.ToString('dd/MM HH:mm:ss'))  $rel`n`n" +
                "Vuelve a compilar la app (sin -SkipAppBuild), o usa -ForceStale solo para depurar.")
}

function Resolve-Iscc {
    $dir = $PSScriptRoot
    for ($i = 0; $i -lt 8; $i++) {
        $candidate = Join-Path $dir 'Scripts\tools\InnoSetup\ISCC.exe'
        if (Test-Path -LiteralPath $candidate) { return $candidate }
        $parent = Split-Path -Parent $dir
        if (-not $parent -or $parent -eq $dir) { break }
        $dir = $parent
    }
    $onPath = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    return $null
}

function Resolve-SharedInno {
    $dir = $PSScriptRoot
    for ($i = 0; $i -lt 8; $i++) {
        $candidate = Join-Path $dir 'Scripts\tools\inno'
        if (Test-Path -LiteralPath $candidate) { return $candidate }
        $parent = Split-Path -Parent $dir
        if (-not $parent -or $parent -eq $dir) { break }
        $dir = $parent
    }
    return $null
}

function Sync-SharedTemplate {
    param([string]$SharedDir, [string]$PackagingDir)
    if (-not $SharedDir) { return }
    $src = Join-Path $SharedDir 'BiglexModernUI.iss'
    $dst = Join-Path $PackagingDir 'BiglexModernUI.iss'
    if ((Test-Path -LiteralPath $src) -and (Test-Path -LiteralPath $PackagingDir)) {
        Copy-Item -LiteralPath $src -Destination $dst -Force
    }
}

function Assert-PackagingInvariants {
    param([string]$SharedDir, [string[]]$SetupFiles)
    if (-not $SharedDir) { return }
    $checker = Join-Path $SharedDir 'Check-Packaging.ps1'
    if (-not (Test-Path -LiteralPath $checker)) { return }
    $pwshExe = (Get-Command pwsh -ErrorAction SilentlyContinue).Source
    if (-not $pwshExe) { $pwshExe = (Get-Command powershell -ErrorAction SilentlyContinue).Source }
    foreach ($setup in $SetupFiles) {
        & $pwshExe -NoProfile -ExecutionPolicy Bypass -File $checker -SetupIss $setup
        if ($LASTEXITCODE -ne 0) {
            Write-Host "ERROR: las invariantes de empaquetado fallan para $setup." -ForegroundColor Red
            exit 1
        }
    }
}

if (-not $SkipAppBuild) {
    Write-Step 'Compilando Synapse en modo release (Rust + GPUI)'
    Push-Location $root
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { Write-Fail "cargo build termino con codigo $LASTEXITCODE" }
    }
    finally { Pop-Location }
} else {
    Write-Step 'Omite la compilacion (-SkipAppBuild)'
}

Assert-BinaryFresh -Exe $exePath -Force:$ForceStale

$v = Get-CargoVersion $root
[IO.File]::WriteAllText("$root\packaging\windows\version.iss", ('#define MyAppVersion "' + $v + '"'), [Text.UTF8Encoding]::new($true))
Write-Step "version.iss regenerado con la version $v"

$sharedInno = Resolve-SharedInno
Sync-SharedTemplate -SharedDir $sharedInno -PackagingDir (Join-Path $root 'packaging\windows')
Assert-PackagingInvariants -SharedDir $sharedInno -SetupFiles @((Join-Path $root 'packaging\windows\setup.iss'))

if (-not $IsccPath) { $IsccPath = Resolve-Iscc }
if (-not $IsccPath) { Write-Fail 'No se localizo ISCC.exe en Scripts\tools\InnoSetup ni en el PATH.' }
Write-Step "Compilando instalador con $IsccPath"
& $IsccPath "$root\packaging\windows\setup.iss" /Q
if ($LASTEXITCODE) { Write-Fail "ISCC termino con codigo $LASTEXITCODE" }

$installer = Join-Path $root "release\Synapse-Setup-$v.exe"
if (-not (Test-Path -LiteralPath $installer)) { Write-Fail "No se genero el instalador esperado: $installer" }
$installerLeaf = Split-Path $installer -Leaf
Get-ChildItem -LiteralPath (Join-Path $root 'release') -File -ErrorAction SilentlyContinue |
    Where-Object {
        ($_.Name -like 'Aurora-Synapse-*.exe') -or
        ($_.Name -like 'Synapse-Setup-*.exe' -and $_.Name -ne $installerLeaf)
    } |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
Write-Step "Instalador generado: $installer ($((Get-Item $installer).Length) bytes)"

$workspaceRoot = Split-Path -Parent $root
$releasesGlobalDir = Join-Path $workspaceRoot '12. Releases\Synapse'
if (Test-Path -LiteralPath (Split-Path $releasesGlobalDir -Parent)) {
    if (-not (Test-Path -LiteralPath $releasesGlobalDir)) {
        New-Item -ItemType Directory -Path $releasesGlobalDir -Force | Out-Null
    }
    Get-ChildItem -LiteralPath $releasesGlobalDir -File |
        Where-Object {
            ($_.Name -like 'Synapse-Setup-*.exe' -and $_.Name -ne $installerLeaf) -or
            ($_.Name -like 'Aurora-Synapse-*.exe')
        } |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
    Copy-Item -LiteralPath $installer -Destination (Join-Path $releasesGlobalDir $installerLeaf) -Force
    Write-Step "Copia sincronizada en 12. Releases\Synapse\$installerLeaf"
}
Write-Step 'Listo.'
