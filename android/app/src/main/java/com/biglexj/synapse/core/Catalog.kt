package com.biglexj.synapse.core

import androidx.annotation.DrawableRes
import com.biglexj.synapse.R

data class EcosystemApp(
    val id: String,
    val name: String,
    val version: String,
    val description: String,
    @param:DrawableRes val iconRes: Int,
    val uriScheme: String,
    val webUrl: String? = null,
    val packageName: String? = null,
    val supportsAndroid: Boolean = false,
    val supportsDesktop: Boolean = true,
)

data class IntentClassification(
    val recommendedAppId: String,
    val reason: String,
)

object EcosystemCatalog {
    val apps: List<EcosystemApp> = listOf(
        EcosystemApp(
            id = "luna",
            name = "Luna Fetch",
            version = "1.3.1",
            description = "Descarga vídeo o audio en máxima calidad.",
            iconRes = R.drawable.app_luna,
            uriScheme = "luna://download?url=",
            webUrl = "https://www.biglexj.com/apps/luna-fetch",
            packageName = "com.biglexj.lunafetch",
            supportsAndroid = true,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "prisma",
            name = "Prisma",
            version = "2.0.4",
            description = "Estación multimedia, captura y conversión.",
            iconRes = R.drawable.app_prisma,
            uriScheme = "prisma://open?path=",
            webUrl = "https://www.biglexj.com/apps/prisma",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "gallerydl",
            name = "Gallery-DL GUI",
            version = "2.0.1",
            description = "Todo tu arte y colecciones, a un clic.",
            iconRes = R.drawable.app_gallerydl,
            uriScheme = "gallerydl://download?url=",
            webUrl = "https://www.biglexj.com/apps/gallerydl",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "prisma-upscaler",
            name = "Prisma Upscaler",
            version = "2.0.0",
            description = "Cada imagen en alta resolución con GPU.",
            iconRes = R.drawable.app_prisma_upscaler,
            uriScheme = "prisma-upscaler://upscale?path=",
            webUrl = "https://github.com/biglexj/Prisma-Upscaler",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "elytesia",
            name = "Ely-Tesia",
            version = "1.0.9",
            description = "Partituras MIDI y piano roll interactivo.",
            iconRes = R.drawable.app_elytesia,
            uriScheme = "elytesia://play?file=",
            webUrl = "https://www.biglexj.com/apps/ely-tesia",
            packageName = "com.biglexj.elytesia",
            supportsAndroid = true,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "lienzo",
            name = "Super Galería",
            version = "1.4.3",
            description = "Visor, editor y reproductor multimedia.",
            iconRes = R.drawable.app_lienzo,
            uriScheme = "supergallery://open",
            webUrl = "https://www.biglexj.com/apps/lienzo",
            packageName = "com.biglexj.lienzo",
            supportsAndroid = true,
            supportsDesktop = false,
        ),
        EcosystemApp(
            id = "wintts",
            name = "WinTTS",
            version = "2.0.1",
            description = "Tu texto narrado localmente en Windows.",
            iconRes = R.drawable.app_wintts,
            uriScheme = "wintts://speak?text=",
            webUrl = "https://www.biglexj.com/apps/wintts",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "lyraflow",
            name = "LyraFlow",
            version = "2.0.1",
            description = "Dictado y transcripción rápida de voz.",
            iconRes = R.drawable.app_lyraflow,
            uriScheme = "lyraflow://listen",
            webUrl = "https://www.biglexj.com/apps/lyraflow",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "davinciflow",
            name = "DaVinci Flow",
            version = "1.0.0",
            description = "Subtítulos directos en línea de tiempo.",
            iconRes = R.drawable.app_davinciflow,
            uriScheme = "davinciflow://timeline",
            webUrl = "https://www.biglexj.com/apps/davinciflow",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "davinci-exportador",
            name = "DaVinci Exportador",
            version = "1.0.0",
            description = "Títulos de Fusion listos para instalar.",
            iconRes = R.drawable.app_davinci_exportador,
            uriScheme = "davinciexport://",
            webUrl = "https://github.com/biglexj/DaVinci-Exportador",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "mouzi",
            name = "MouziFlow",
            version = "1.0.0",
            description = "Tus archivos y descargas en su sitio.",
            iconRes = R.drawable.app_mouzi,
            uriScheme = "mouzi://organize",
            webUrl = "https://www.biglexj.com/apps/mouziflow",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "nubix",
            name = "Nubix",
            version = "1.0.0",
            description = "Compara con Drive y sincroniza seguro.",
            iconRes = R.drawable.app_nubix,
            uriScheme = "nubix://sync",
            webUrl = "https://www.biglexj.com/desarrollo",
            supportsAndroid = false,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "pixistore",
            name = "Pixi Store",
            version = "Web",
            description = "Tienda de temas, presets y extensiones.",
            iconRes = R.drawable.app_pixistore,
            uriScheme = "https://pixi.qzz.io/",
            webUrl = "https://pixi.qzz.io/",
            supportsAndroid = true,
            supportsDesktop = true,
        ),
        EcosystemApp(
            id = "aurora-web",
            name = "Biglex J web",
            version = "Web",
            description = "Portal oficial multimedia y comunidad.",
            iconRes = R.drawable.app_aurora,
            uriScheme = "https://www.biglexj.com/",
            webUrl = "https://www.biglexj.com/",
            supportsAndroid = true,
            supportsDesktop = true,
        ),
    )

    fun findById(id: String): EcosystemApp? = apps.firstOrNull { it.id == id }

    fun classifyIntent(input: String): IntentClassification? {
        val trimmed = input.trim().lowercase()
        if (trimmed.isEmpty()) return null

        val galleryDomains = listOf(
            "deviantart.com", "pixiv.net", "artstation.com",
            "danbooru", "gelbooru", "safebooru",
            "e-hentai.org", "pinterest.com", "imgur.com",
        )
        if (galleryDomains.any { it in trimmed }) {
            return IntentClassification("gallerydl", "Galería de ilustraciones detectada")
        }

        val mediaDomains = listOf(
            "youtube.com", "youtu.be", "tiktok.com", "instagram.com",
            "twitter.com", "x.com", "soundcloud.com", "twitch.tv", "bilibili.com",
        )
        if (mediaDomains.any { it in trimmed }) {
            return IntentClassification("luna", "Vídeo o audio en streaming detectado")
        }

        if (listOf(".mid", ".midi", ".kar", ".elytheme.json").any { trimmed.endsWith(it) }) {
            return IntentClassification("elytesia", "Archivo MIDI o tema interactivo")
        }
        if (trimmed.endsWith(".m4a")) {
            return IntentClassification("lyraflow", "Nota de voz para transcripción")
        }
        if (listOf(".mp4", ".mkv", ".mp3", ".flac", ".wav", ".ogg", ".webm").any { trimmed.endsWith(it) }) {
            return IntentClassification("prisma", "Archivo multimedia")
        }
        if (listOf(".png", ".jpg", ".jpeg", ".webp").any { trimmed.endsWith(it) }) {
            return IntentClassification("prisma-upscaler", "Imagen lista para mejorar resolución")
        }
        if (listOf(".txt", ".md", ".epub").any { trimmed.endsWith(it) }) {
            return IntentClassification("wintts", "Texto o documento para narración")
        }
        return null
    }
}
