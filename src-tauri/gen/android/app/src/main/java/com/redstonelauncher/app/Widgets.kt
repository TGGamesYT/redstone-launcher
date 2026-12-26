package com.redstonelauncher.app

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File

/**
 * The home-screen widgets: the desktop home page's segments on the phone.
 *
 * The launcher's backend writes what each one shows into its data folder
 * (crates/redstone-core/src/ipc/widgets.rs) -- so a widget is drawn from
 * files, and works while the launcher is not running -- and asks for them to
 * be drawn again when it has (HomeScreenPlugin.widgets). Tapping a widget
 * opens the launcher at its page; tapping an instance starts it.
 */
object Widgets {
    private const val PREFS = "redstone-widgets"

    fun setDir(ctx: Context, dir: String) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("dir", dir).apply()
    }

    private fun dir(ctx: Context): File? =
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("dir", null)?.let { File(it) }

    fun read(ctx: Context, name: String): JSONObject? = try {
        dir(ctx)?.let { File(it, name) }?.takeIf { it.exists() }?.readText()?.let { JSONObject(it) }
    } catch (_: Exception) { null }

    /** A picture the backend wrote, scaled without smoothing (they are pixel art). */
    fun picture(ctx: Context, name: String?, size: Int): Bitmap? {
        if (name.isNullOrBlank()) return null
        val f = dir(ctx)?.let { File(it, name) } ?: return null
        if (!f.exists()) return null
        val b = BitmapFactory.decodeFile(f.absolutePath) ?: return null
        if (b.width >= size) return b
        val k = (size / b.width).coerceAtLeast(1)
        return Bitmap.createScaledBitmap(b, b.width * k, b.height * k, false)
    }

    data class Theme(val card: Int, val accent: Int, val text: Int, val dim: Int)

    fun theme(ctx: Context): Theme {
        val t = read(ctx, "theme.json")
        fun col(k: String, d: String): Int = try { Color.parseColor(t?.optString(k)?.takeIf { it.startsWith("#") } ?: d) } catch (_: Exception) { Color.parseColor(d) }
        val secondary = col("secondary", "#ff4d4d")
        // The card is the launcher's panels: its second colour, darkened.
        val card = Color.rgb((Color.red(secondary) * 0.32).toInt(), (Color.green(secondary) * 0.32).toInt(), (Color.blue(secondary) * 0.32).toInt())
        val text = col("text", "#ffffff")
        return Theme(card, col("base", "#b30c0c"), text, Color.argb(170, Color.red(text), Color.green(text), Color.blue(text)))
    }

    fun open(ctx: Context, link: String, code: Int): PendingIntent {
        val i = Intent(Intent.ACTION_VIEW, Uri.parse(link)).setPackage(ctx.packageName)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        return PendingIntent.getActivity(ctx, code, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    fun page(ctx: Context, page: String, code: Int) = open(ctx, "redstonelauncher://page?p=" + Uri.encode(page), code)

    /** The card every widget sits on, in the launcher's colours. */
    fun card(ctx: Context, v: RemoteViews, th: Theme) {
        v.setInt(R.id.w_bg, "setColorFilter", th.card)
        v.setInt(R.id.w_title, "setTextColor", th.text)
    }

    private val providers = listOf(
        RecentWidget::class.java, NewsWidget::class.java, PlayerWidget::class.java,
        PlaytimeWidget::class.java, FriendsWidget::class.java,
    )

    fun updateAll(ctx: Context) {
        val m = AppWidgetManager.getInstance(ctx)
        for (p in providers) {
            val ids = m.getAppWidgetIds(ComponentName(ctx, p))
            if (ids.isEmpty()) continue
            ctx.sendBroadcast(Intent(ctx, p).setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids))
        }
    }
}

/** Shared by every widget: draw `build()` into each of its instances. */
abstract class LauncherWidget : AppWidgetProvider() {
    abstract fun build(ctx: Context, th: Widgets.Theme): RemoteViews
    override fun onUpdate(ctx: Context, m: AppWidgetManager, ids: IntArray) {
        val th = Widgets.theme(ctx)
        for (id in ids) {
            try { m.updateAppWidget(id, build(ctx, th)) } catch (_: Exception) { }
        }
    }
}

/** Continue playing: the last three instances, each one tap from playing. */
class RecentWidget : LauncherWidget() {
    override fun build(ctx: Context, th: Widgets.Theme): RemoteViews {
        val v = RemoteViews(ctx.packageName, R.layout.widget_recent)
        Widgets.card(ctx, v, th)
        v.setOnClickPendingIntent(R.id.w_title, Widgets.page(ctx, "instances.html", 100))
        val rows = listOf(Triple(R.id.r0, R.id.r0_icon, Pair(R.id.r0_name, R.id.r0_sub)),
            Triple(R.id.r1, R.id.r1_icon, Pair(R.id.r1_name, R.id.r1_sub)),
            Triple(R.id.r2, R.id.r2_icon, Pair(R.id.r2_name, R.id.r2_sub)))
        val items = Widgets.read(ctx, "recent.json")?.optJSONArray("items")
        val n = items?.length() ?: 0
        v.setViewVisibility(R.id.w_empty, if (n == 0) View.VISIBLE else View.GONE)
        v.setInt(R.id.w_empty, "setTextColor", th.dim)
        for ((i, r) in rows.withIndex()) {
            if (i >= n) { v.setViewVisibility(r.first, View.GONE); continue }
            val it = items!!.getJSONObject(i)
            v.setViewVisibility(r.first, View.VISIBLE)
            v.setTextViewText(r.third.first, it.optString("name"))
            v.setInt(r.third.first, "setTextColor", th.text)
            val sub = listOf(it.optString("sub"), it.optString("played")).filter { s -> s.isNotBlank() && s != "null" }.joinToString(" · ")
            v.setTextViewText(r.third.second, sub)
            v.setInt(r.third.second, "setTextColor", th.dim)
            val pic = Widgets.picture(ctx, it.optString("icon"), 96)
            if (pic != null) v.setImageViewBitmap(r.second, pic) else v.setImageViewResource(r.second, R.mipmap.ic_launcher)
            v.setOnClickPendingIntent(r.first, Widgets.open(ctx, it.optString("link"), 110 + i))
        }
        return v
    }
}

/** Latest from Mojang: the newest article. */
class NewsWidget : LauncherWidget() {
    override fun build(ctx: Context, th: Widgets.Theme): RemoteViews {
        val v = RemoteViews(ctx.packageName, R.layout.widget_news)
        Widgets.card(ctx, v, th)
        val n = Widgets.read(ctx, "news.json")
        v.setTextViewText(R.id.n_head, n?.optString("title")?.takeIf { it.isNotBlank() } ?: "Open the launcher to load the news")
        v.setInt(R.id.n_head, "setTextColor", th.text)
        v.setTextViewText(R.id.n_tag, n?.optString("tag")?.takeIf { it.isNotBlank() && it != "null" } ?: "")
        v.setInt(R.id.n_tag, "setTextColor", th.accent)
        val pic = Widgets.picture(ctx, n?.optString("image"), 0)
        if (pic != null) { v.setImageViewBitmap(R.id.n_image, pic); v.setViewVisibility(R.id.n_image, View.VISIBLE) }
        else v.setViewVisibility(R.id.n_image, View.GONE)
        val url = n?.optString("url")?.takeIf { it.startsWith("https://") }
        v.setOnClickPendingIntent(R.id.w_root,
            if (url != null) PendingIntent.getActivity(ctx, 200, Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE)
            else Widgets.page(ctx, "index.html", 201))
        return v
    }
}

/** Your player: the selected account. */
class PlayerWidget : LauncherWidget() {
    override fun build(ctx: Context, th: Widgets.Theme): RemoteViews {
        val v = RemoteViews(ctx.packageName, R.layout.widget_player)
        Widgets.card(ctx, v, th)
        val p = Widgets.read(ctx, "player.json")
        v.setTextViewText(R.id.p_name, p?.optString("name") ?: "Player")
        v.setInt(R.id.p_name, "setTextColor", th.text)
        v.setTextViewText(R.id.p_kind, p?.optString("kind") ?: "")
        v.setInt(R.id.p_kind, "setTextColor", th.dim)
        val pic = Widgets.picture(ctx, p?.optString("head"), 128)
        if (pic != null) v.setImageViewBitmap(R.id.p_head, pic) else v.setImageViewResource(R.id.p_head, R.mipmap.ic_launcher)
        v.setOnClickPendingIntent(R.id.w_root, Widgets.page(ctx, "profile-manager.html", 300))
        return v
    }
}

/** Play time: the total, and the instance played most. */
class PlaytimeWidget : LauncherWidget() {
    override fun build(ctx: Context, th: Widgets.Theme): RemoteViews {
        val v = RemoteViews(ctx.packageName, R.layout.widget_playtime)
        Widgets.card(ctx, v, th)
        val p = Widgets.read(ctx, "playtime.json")
        v.setTextViewText(R.id.t_total, p?.optString("total") ?: "0 min")
        v.setInt(R.id.t_total, "setTextColor", th.text)
        val top = p?.optString("top")?.takeIf { it.isNotBlank() && it != "null" } ?: "${p?.optInt("sessions") ?: 0} sessions"
        v.setTextViewText(R.id.t_sub, top)
        v.setInt(R.id.t_sub, "setTextColor", th.dim)
        v.setOnClickPendingIntent(R.id.w_root, Widgets.page(ctx, "index.html", 400))
        return v
    }
}

/** Friends: who is online. */
class FriendsWidget : LauncherWidget() {
    override fun build(ctx: Context, th: Widgets.Theme): RemoteViews {
        val v = RemoteViews(ctx.packageName, R.layout.widget_friends)
        Widgets.card(ctx, v, th)
        val f = Widgets.read(ctx, "friends.json")
        val online = f?.optInt("online") ?: 0
        val total = f?.optInt("total") ?: 0
        v.setTextViewText(R.id.f_count, if (total == 0) (f?.optString("note")?.takeIf { it.isNotBlank() && it != "null" } ?: "No friends yet") else "$online of $total online")
        v.setInt(R.id.f_count, "setTextColor", th.dim)
        val rows = listOf(Triple(R.id.f0, R.id.f0_head, R.id.f0_name), Triple(R.id.f1, R.id.f1_head, R.id.f1_name),
            Triple(R.id.f2, R.id.f2_head, R.id.f2_name), Triple(R.id.f3, R.id.f3_head, R.id.f3_name))
        val items = f?.optJSONArray("items")
        for ((i, r) in rows.withIndex()) {
            val it = items?.optJSONObject(i)
            if (it == null) { v.setViewVisibility(r.first, View.GONE); continue }
            v.setViewVisibility(r.first, View.VISIBLE)
            v.setTextViewText(r.third, it.optString("name") + if (it.optBoolean("online")) "  ●" else "")
            v.setInt(r.third, "setTextColor", if (it.optBoolean("online")) th.text else th.dim)
            val pic = Widgets.picture(ctx, it.optString("head"), 64)
            if (pic != null) v.setImageViewBitmap(r.second, pic) else v.setImageViewResource(r.second, R.mipmap.ic_launcher)
        }
        v.setOnClickPendingIntent(R.id.w_root, Widgets.page(ctx, "index.html", 500))
        return v
    }
}
