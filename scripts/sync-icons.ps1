# Sync & Convert Icons from Source to Synapse (assets/)
# La biblioteca canonica vive en Imágenes/03_Proyectos/02_Development/Icons/Applications
# o en la ruta indicada por AURORA_ICON_LIBRARY.
# Sin rutas absolutas al disco local (Core: command-scripts-standard, pto 4).
$projectRoot = Split-Path -Parent $PSScriptRoot
$workspaceRoot = Split-Path -Parent $projectRoot
$driveRoot = (Split-Path -Qualifier $workspaceRoot) + '\'

$sourceDir = if ($env:AURORA_ICON_LIBRARY) {
    $env:AURORA_ICON_LIBRARY
} else {
    Join-Path $driveRoot 'Imágenes\03_Proyectos\02_Development\Icons\Applications'
}

$targetAssetsDir = Join-Path $projectRoot 'assets\icons'

$mappings = @{
    "DaVinci-Exportador" = "davinci-exportador"
    "DaVinciFlow"        = "davinci-flow"
    "Ely-Tesia"          = "ely-tesia"
    "ElyIntelligence"    = "ely-intelligence"
    "Gallery-DL-GUI"     = "gallery-dl-gui"
    "Lienzo"             = "lienzo-gallery"
    "LunaYTDLP"          = "luna-fetch"
    "LyraFlow"           = "lyraflow"
    "MouziFlow"          = "mouziflow"
    "Prisma"             = "prisma"
    "WinTTS"             = "wintts"
}

foreach ($srcFolder in $mappings.Keys) {
    $slug = $mappings[$srcFolder]
    $fullSrcPath = Join-Path $sourceDir $srcFolder
    $destAssets = Join-Path $targetAssetsDir $slug

    New-Item -ItemType Directory -Force -Path $destAssets | Out-Null

    # 1. Main Icon (Standard with background)
    $mainCandidates = @(
        "$fullSrcPath\$srcFolder.webp",
        "$fullSrcPath\$srcFolder.png",
        "$fullSrcPath\icon.webp",
        "$fullSrcPath\icon.png",
        "$fullSrcPath\1080x1080.png",
        "$fullSrcPath\300x300.png"
    )
    $mainSrc = $mainCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1

    if ($mainSrc) {
        Write-Host "Converting Standard Icon for $slug ($mainSrc)..."
        if ($mainSrc.EndsWith(".webp")) {
            Copy-Item "$mainSrc" "$destAssets\icon.webp" -Force
            $companionPng = [System.IO.Path]::ChangeExtension($mainSrc, ".png")
            if (Test-Path $companionPng) {
                Copy-Item "$companionPng" "$destAssets\icon.png" -Force
            } else {
                & magick "$mainSrc" "$destAssets\icon.png"
            }
        } else {
            & magick "$mainSrc" -quality 92 "$destAssets\icon.webp"
            Copy-Item "$mainSrc" "$destAssets\icon.png" -Force
        }
    }

    # 2. Transparent Icon (Emblem variant)
    $transCandidates = @(
        "$fullSrcPath\$srcFolder-transparent.webp",
        "$fullSrcPath\$srcFolder-transparent.png",
        "$fullSrcPath\icon-transparent.webp",
        "$fullSrcPath\icon-transparent.png",
        "$fullSrcPath\LyraFlow-transparent.webp",
        "$fullSrcPath\LyraFlow-transparent.png",
        "$fullSrcPath\WinTTS-transparent.webp",
        "$fullSrcPath\WinTTS-transparent.png",
        "$fullSrcPath\MouziFlow-transparent.webp",
        "$fullSrcPath\MouziFlow-transparent.png",
        "$fullSrcPath\Prisma-transparent.webp",
        "$fullSrcPath\Prisma-transparent.png",
        "$fullSrcPath\Gallery-DL-GUI-transparent.webp",
        "$fullSrcPath\Gallery-DL-GUI-transparent.png",
        "$fullSrcPath\LunaYTDLP-transparent.webp",
        "$fullSrcPath\LunaYTDLP-transparent.png"
    )
    $transSrc = $transCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1

    if ($transSrc) {
        Write-Host "Converting Transparent Icon for $slug ($transSrc)..."
        if ($transSrc.EndsWith(".webp")) {
            Copy-Item "$transSrc" "$destAssets\icon-transparent.webp" -Force
            $companionPng = [System.IO.Path]::ChangeExtension($transSrc, ".png")
            if (Test-Path $companionPng) {
                Copy-Item "$companionPng" "$destAssets\icon-transparent.png" -Force
            } else {
                & magick "$transSrc" "$destAssets\icon-transparent.png"
            }
        } else {
            & magick "$transSrc" -quality 92 "$destAssets\icon-transparent.webp"
            Copy-Item "$transSrc" "$destAssets\icon-transparent.png" -Force
        }
    }
}

# 3. Pixi Store & Ely Intelligence
if (Test-Path "$targetAssetsDir\pixi-store\biglexstore.png") {
    & magick "$targetAssetsDir\pixi-store\biglexstore.png" -quality 92 "$targetAssetsDir\pixi-store\icon.webp"
}

if (Test-Path "$targetAssetsDir\ely-intelligence\ely-intelligence.webp") {
    Copy-Item "$targetAssetsDir\ely-intelligence\ely-intelligence.webp" "$targetAssetsDir\ely-intelligence\icon.webp" -Force
}

# 4. Synapse Branding Icons (GPUI + Windows resource icon.ico + tray-icon.png)
$auroraSrcAppDir = Join-Path $sourceDir "Aurora-Synapse"
$brandingDir = Join-Path $projectRoot 'assets\branding\icons'
New-Item -ItemType Directory -Force -Path $brandingDir | Out-Null

if (Test-Path $auroraSrcAppDir) {
    $mainWebp = Join-Path $auroraSrcAppDir "Aurora-Synapse.webp"
    $transWebp = Join-Path $auroraSrcAppDir "Aurora-Synapse-transparent.webp"
    if (Test-Path $mainWebp) {
        Copy-Item $mainWebp "$brandingDir\icon.webp" -Force
        & magick $mainWebp "$brandingDir\icon.png"
        & magick $mainWebp -define icon:auto-resize=256,128,64,48,32,16 "$brandingDir\icon.ico"
        Copy-Item "$brandingDir\icon.ico" (Join-Path $projectRoot 'packaging\windows\icon.ico') -Force
    }
    if (Test-Path $transWebp) {
        Copy-Item $transWebp "$brandingDir\icon-transparent.webp" -Force
        & magick $transWebp "$brandingDir\icon-transparent.png"
        & magick $transWebp -resize 64x64 "$brandingDir\tray-icon.png"
    }
}

# 5. Iconos del ecosistema desde los repos del proyecto
$ecosystemRoots = @{
    "aurora"          = @((Join-Path $workspaceRoot 'Aurora---Blog\AuroraHub\src-tauri\icons\128x128.png'))
    "prisma-upscaler" = @((Join-Path $workspaceRoot 'Prisma-Upscaler\assets\branding\icons\icon.png'))
    "nubix"           = @(
        (Join-Path $workspaceRoot 'Nubix\assets\branding\icons\icon.png'),
        (Join-Path $workspaceRoot 'Nubix\src-tauri\icons\128x128.png')
    )
}
$ecosystemTransparent = @{
    "prisma-upscaler" = Join-Path $workspaceRoot 'Prisma-Upscaler\assets\branding\icons\icon-transparent.png'
    "nubix"           = Join-Path $workspaceRoot 'Nubix\assets\branding\icons\icon-transparent.png'
}

foreach ($slug in $ecosystemRoots.Keys) {
    $src = $ecosystemRoots[$slug] | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if (-not $src) {
        Write-Host "OMITIDO ${slug}: no existe fuente de icono" -ForegroundColor Yellow
        continue
    }
    $dest = Join-Path $targetAssetsDir $slug
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    & magick "$src" -quality 92 "$dest\icon.webp"
    & magick "$src" "$dest\icon.png"
    Write-Host "Icono del ecosistema generado: $slug" -ForegroundColor Green
}

foreach ($slug in $ecosystemTransparent.Keys) {
    $src = $ecosystemTransparent[$slug]
    if (-not (Test-Path -LiteralPath $src)) { continue }
    $dest = Join-Path $targetAssetsDir $slug
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    & magick "$src" -quality 92 "$dest\icon-transparent.webp"
}

Write-Host "✅ Icons synchronized and converted to WebP successfully!"
