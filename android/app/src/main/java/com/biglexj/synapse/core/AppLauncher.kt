package com.biglexj.synapse.core

import android.content.Context
import android.content.Intent
import android.net.Uri

object AppLauncher {
    fun launchLocal(context: Context, app: EcosystemApp, content: String): Result<String> = runCatching {
        val payload = content.trim()
        val pkg = app.packageName

        if (pkg != null && payload.isNotEmpty()) {
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_TEXT, payload)
                setPackage(pkg)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (sendIntent.resolveActivity(context.packageManager) != null) {
                context.startActivity(sendIntent)
                return@runCatching "Enviado a ${app.name}"
            }
        }

        if (pkg != null) {
            val launchIntent = context.packageManager.getLaunchIntentForPackage(pkg)?.apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (launchIntent != null) {
                context.startActivity(launchIntent)
                return@runCatching "Abriendo ${app.name}"
            }
        }

        val targetUri = if (payload.isNotEmpty() && app.uriScheme.endsWith("=")) {
            "${app.uriScheme}${Uri.encode(payload)}"
        } else {
            app.webUrl ?: app.uriScheme
        }
        val viewIntent = Intent(Intent.ACTION_VIEW, Uri.parse(targetUri)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(viewIntent)
        "Abriendo ${app.name}"
    }

    fun openExternalUrl(context: Context, url: String) {
        runCatching {
            context.startActivity(
                Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                },
            )
        }
    }
}
