package com.redstonelauncher.app

import android.content.Context
import android.content.res.XmlResourceParser
import android.os.Build
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import net.kdt.pojavlaunch.Tools
import net.kdt.pojavlaunch.prefs.LauncherPreferences
import org.xmlpull.v1.XmlPullParser
import java.io.File

/**
 * Amethyst's own settings, for the launcher's Settings page on a phone
 * (frontend/amethyst-settings.js). Read from Amethyst's preference screens
 * (res/xml/pref_*.xml) as they are, so every one of its options is offered
 * without being copied here by hand, and saved where Amethyst reads them.
 *
 * Plus what Amethyst sets elsewhere: the renderer (per profile in Amethyst;
 * one choice here, given to the game's profile at launch, see
 * AmethystPlugin.start) and the control layout.
 */
object AmethystSettings {
    /** The launcher's renderer choice; empty: Amethyst picks one. */
    const val RENDERER = "redstone_renderer"

    private const val ANDROID = "http://schemas.android.com/apk/res/android"
    private const val APP = "http://schemas.android.com/apk/res-auto"

    // The screens, in Amethyst's order. pref_java is left out: memory and
    // Java arguments are the launcher's own settings; pref_main only links
    // to the others.
    private val SCREENS = listOf(
        "pref_video" to "Video",
        "pref_renderer" to "Renderer",
        "pref_control" to "Controls",
        "pref_misc" to "Miscellaneous",
        "pref_experimental" to "Experimental",
    )

    // The sliders whose starting value Amethyst works out in code rather
    // than giving in the XML (its settings fragments), in the units stored.
    private fun sliderDefault(key: String): Int? = when (key) {
        "timeLongPressTrigger" -> LauncherPreferences.PREF_LONGPRESS_TRIGGER
        "buttonscale" -> LauncherPreferences.PREF_BUTTONSIZE.toInt()
        "mousescale" -> (LauncherPreferences.PREF_MOUSESCALE * 100).toInt()
        "mousespeed" -> (LauncherPreferences.PREF_MOUSESPEED * 100).toInt()
        "gamepad_deadzone_scale" -> (LauncherPreferences.PREF_DEADZONE_SCALE * 100).toInt()
        "gyroSensitivity" -> (LauncherPreferences.PREF_GYRO_SENSITIVITY * 100).toInt()
        "gyroSampleRate" -> LauncherPreferences.PREF_GYRO_SAMPLE_RATE
        "touchControllerVibrateLength" -> LauncherPreferences.PREF_TOUCHCONTROLLER_VIBRATE_LENGTH
        "resolutionRatio" -> (LauncherPreferences.PREF_SCALE_FACTOR * 100).toInt().let { if (it < 25) 100 else it }
        else -> null
    }

    private fun suffix(key: String): String = when (key) {
        "timeLongPressTrigger", "gyroSampleRate", "touchControllerVibrateLength" -> " ms"
        "buttonscale", "mousescale", "mousespeed", "gamepad_deadzone_scale", "gyroSensitivity", "resolutionRatio" -> " %"
        else -> ""
    }

    // Shown only where Amethyst shows them.
    private fun hidden(ctx: Context, key: String?): Boolean = when (key) {
        "gyroCategory" -> !Tools.deviceSupportsGyro(ctx)
        "ignoreNotch" -> Build.VERSION.SDK_INT < Build.VERSION_CODES.P || LauncherPreferences.PREF_NOTCH_SIZE <= 0
        "allocation", "javaArgs" -> true
        else -> false
    }

    private fun text(ctx: Context, p: XmlResourceParser, ns: String, name: String): String? {
        val id = p.getAttributeResourceValue(ns, name, 0)
        if (id != 0) return try { ctx.getString(id) } catch (e: Exception) { null }
        return p.getAttributeValue(ns, name)
    }

    private fun int(ctx: Context, p: XmlResourceParser, ns: String, name: String): Int? {
        val id = p.getAttributeResourceValue(ns, name, 0)
        if (id != 0) return try { ctx.resources.getInteger(id) } catch (e: Exception) { null }
        return p.getAttributeValue(ns, name)?.toIntOrNull()
    }

    private fun array(ctx: Context, p: XmlResourceParser, name: String): Array<String>? {
        val id = p.getAttributeResourceValue(ANDROID, name, 0)
        return if (id != 0) try { ctx.resources.getStringArray(id) } catch (e: Exception) { null } else null
    }

    /** Every setting, in groups: what it is, its choices and its value now. */
    fun describe(ctx: Context): JSObject {
        LauncherPreferences.loadPreferences(ctx)
        val prefs = LauncherPreferences.DEFAULT_PREF
        val all = prefs.all
        val groups = JSArray()

        // The launcher's own first: the renderer and the control layout.
        val first = JSArray()
        val rl = Tools.getCompatibleRenderers(ctx)
        val rChoices = JSArray().apply {
            put(JSObject().put("v", "").put("t", "Automatic (Amethyst chooses)"))
            rl.rendererIds.forEachIndexed { i, id -> put(JSObject().put("v", id).put("t", rl.rendererDisplayNames[i])) }
        }
        first.put(JSObject().put("key", RENDERER).put("type", "list").put("title", "Renderer")
            .put("summary", "How the game is drawn. Some renderers suit some versions and mods better.")
            .put("choices", rChoices).put("value", prefs.getString(RENDERER, "")))
        val layouts = JSArray()
        File(Tools.CTRLMAP_PATH).listFiles { f -> f.isFile && f.name.endsWith(".json") }?.sortedBy { it.name.lowercase() }?.forEach {
            layouts.put(JSObject().put("v", it.absolutePath).put("t", it.nameWithoutExtension))
        }
        first.put(JSObject().put("key", "defaultCtrl").put("type", "list").put("title", "Control layout")
            .put("summary", "The on-screen buttons in game.").put("choices", layouts)
            .put("value", prefs.getString("defaultCtrl", Tools.CTRLDEF_FILE)))
        first.put(JSObject().put("type", "actions").put("actions", JSArray().apply {
            put(JSObject().put("id", "editControls").put("t", "Edit the controls").put("icon", "gamepad"))
            put(JSObject().put("id", "importControls").put("t", "Import a layout").put("icon", "file_download"))
        }))
        groups.put(JSObject().put("title", "Game").put("items", first))

        for ((screen, fallback) in SCREENS) {
            val id = ctx.resources.getIdentifier(screen, "xml", ctx.packageName)
            if (id == 0) continue
            val p = ctx.resources.getXml(id)
            var group = JSObject().put("title", fallback)
            var items = JSArray()
            var skipDepth = -1
            fun flush() {
                if (items.length() > 0) groups.put(group.put("items", items))
                items = JSArray()
            }
            while (p.next() != XmlPullParser.END_DOCUMENT) {
                if (p.eventType == XmlPullParser.END_TAG && skipDepth == p.depth) skipDepth = -1
                if (p.eventType != XmlPullParser.START_TAG || skipDepth >= 0) continue
                val tag = p.name.substringAfterLast('.')
                val key = p.getAttributeValue(ANDROID, "key")
                if (hidden(ctx, key)) { if (tag == "PreferenceCategory") skipDepth = p.depth; continue }
                val title = text(ctx, p, ANDROID, "title") ?: key ?: continue
                val summary = text(ctx, p, ANDROID, "summary")
                when {
                    tag == "PreferenceCategory" -> { flush(); group = JSObject().put("title", "$fallback: $title") }
                    key == null -> {}
                    tag.startsWith("Switch") || tag == "CheckBoxPreference" -> {
                        val def = p.getAttributeBooleanValue(ANDROID, "defaultValue", false)
                        items.put(JSObject().put("key", key).put("type", "switch").put("title", title).put("summary", summary)
                            .put("value", (all[key] as? Boolean) ?: def))
                    }
                    tag == "ListPreference" -> {
                        val names = array(ctx, p, "entries") ?: continue
                        val values = array(ctx, p, "entryValues") ?: continue
                        val choices = JSArray()
                        names.indices.forEach { i -> if (i < values.size) choices.put(JSObject().put("v", values[i]).put("t", names[i])) }
                        items.put(JSObject().put("key", key).put("type", "list").put("title", title).put("summary", summary)
                            .put("choices", choices).put("value", (all[key] as? String) ?: text(ctx, p, ANDROID, "defaultValue") ?: values.firstOrNull()))
                    }
                    tag == "EditTextPreference" -> {
                        items.put(JSObject().put("key", key).put("type", "text").put("title", title).put("summary", summary)
                            .put("value", (all[key] as? String) ?: text(ctx, p, ANDROID, "defaultValue") ?: ""))
                    }
                    tag == "CustomSeekBarPreference" || tag == "SeekBarPreference" -> {
                        val min = int(ctx, p, APP, "min") ?: 0
                        val max = int(ctx, p, ANDROID, "max") ?: 100
                        val step = int(ctx, p, APP, "seekBarIncrement") ?: 1
                        val value = (all[key] as? Int) ?: sliderDefault(key) ?: int(ctx, p, ANDROID, "defaultValue") ?: min
                        items.put(JSObject().put("key", key).put("type", "slider").put("title", title).put("summary", summary)
                            .put("min", min).put("max", max).put("step", step).put("suffix", suffix(key)).put("value", value))
                    }
                    // Buttons that open screens or ask questions of their own
                    // (gamepad remapping, the experimental-settings quiz) stay
                    // in Amethyst.
                    else -> {}
                }
            }
            flush()
            p.close()
        }
        return JSObject().put("groups", groups)
    }

    /** One setting saved where Amethyst reads it, and read again. */
    fun set(ctx: Context, key: String, type: String, value: Any?) {
        val e = LauncherPreferences.DEFAULT_PREF.edit()
        when (type) {
            "switch" -> e.putBoolean(key, value == true || value == "true")
            "slider" -> e.putInt(key, (value as? Number)?.toInt() ?: value.toString().toDouble().toInt())
            else -> e.putString(key, value?.toString() ?: "")
        }
        e.commit()
        LauncherPreferences.loadPreferences(ctx)
    }
}
