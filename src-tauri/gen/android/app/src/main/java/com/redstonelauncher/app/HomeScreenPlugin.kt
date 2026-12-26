package com.redstonelauncher.app

import android.app.Activity
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class PinArgs {
    var id: String = ""
    var label: String = ""
    var link: String = ""
    var icon: String? = null
}

@InvokeArg
class SiteArgs {
    var url: String = ""
    var title: String = ""
    var hosts: Array<String> = arrayOf()
    var dir: String? = null
    var keep: String? = null
}

@InvokeArg
class WidgetsArgs {
    var dir: String = ""
}

/**
 * The launcher on the phone's home screen (src-tauri/src/android.rs):
 *
 *  - pinned shortcuts: an instance or a server, opening the same
 *    redstonelauncher:// link a desktop shortcut does;
 *  - the widgets (Widgets.kt): told where the backend keeps their data and
 *    redrawn whenever it has written it again.
 */
@TauriPlugin
class HomeScreenPlugin(private val activity: Activity) : Plugin(activity) {

    @Command
    fun pin(invoke: Invoke) {
        val a = invoke.parseArgs(PinArgs::class.java)
        if (!ShortcutManagerCompat.isRequestPinShortcutSupported(activity)) {
            invoke.reject("This home screen does not take shortcuts from apps.")
            return
        }
        val icon = a.icon?.let { File(it) }?.takeIf { it.exists() }?.let { BitmapFactory.decodeFile(it.absolutePath) }
            ?.let { IconCompat.createWithBitmap(it) }
            ?: IconCompat.createWithResource(activity, R.mipmap.ic_launcher)
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(a.link)).setPackage(activity.packageName)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        val info = ShortcutInfoCompat.Builder(activity, a.id.ifBlank { a.link })
            .setShortLabel(a.label.ifBlank { "Minecraft" }.take(24))
            .setLongLabel(a.label.ifBlank { "Minecraft" })
            .setIcon(icon)
            .setIntent(intent)
            .build()
        if (ShortcutManagerCompat.requestPinShortcut(activity, info, null)) invoke.resolve()
        else invoke.reject("The home screen did not take the shortcut.")
    }

    /** Somebody else's site in the launcher (SiteActivity); resolves when it is closed. */
    @Command
    fun site(invoke: Invoke) {
        val a = invoke.parseArgs(SiteArgs::class.java)
        val i = Intent(activity, SiteActivity::class.java)
            .putExtra("url", a.url).putExtra("title", a.title).putExtra("hosts", a.hosts)
            .putExtra("dir", a.dir).putExtra("keep", a.keep)
        startActivityForResult(invoke, i, "siteResult")
    }

    @ActivityCallback
    fun siteResult(invoke: Invoke, result: ActivityResult) {
        val ret = JSObject()
        val saved = JSArray(); result.data?.getStringArrayListExtra("saved")?.forEach { saved.put(it) }
        val failed = JSArray(); result.data?.getStringArrayListExtra("failed")?.forEach { failed.put(it) }
        ret.put("saved", saved)
        ret.put("failed", failed)
        invoke.resolve(ret)
    }

    @Command
    fun widgets(invoke: Invoke) {
        val a = invoke.parseArgs(WidgetsArgs::class.java)
        Widgets.setDir(activity, a.dir)
        Widgets.updateAll(activity)
        invoke.resolve()
    }
}
