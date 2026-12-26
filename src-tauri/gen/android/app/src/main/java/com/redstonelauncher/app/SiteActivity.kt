package com.redstonelauncher.app

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/**
 * Somebody else's website inside the launcher, where a desktop opens it in a
 * window of its own (the phone has one window): shulkr's schematics.
 *
 * It stays on the hosts it was given -- anything else opens in the browser
 * -- and a download it starts is saved into the folder it was given (the
 * instance's schematics), as the desktop's window does. When it is closed
 * it says which files arrived (SitePlugin hands them to the backend).
 */
class SiteActivity : Activity() {
    private lateinit var web: WebView
    private val saved = ArrayList<String>()
    private val failed = ArrayList<String>()

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val url = intent.getStringExtra("url") ?: run { finish(); return }
        val hosts = intent.getStringArrayExtra("hosts") ?: arrayOf()
        val dir = intent.getStringExtra("dir")?.let { File(it) }
        val keep = intent.getStringExtra("keep")?.let { Regex(it, RegexOption.IGNORE_CASE) }
        title = intent.getStringExtra("title") ?: "Redstone Launcher"

        web = WebView(this)
        web.layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        web.settings.javaScriptEnabled = true
        web.settings.domStorageEnabled = true
        CookieManager.getInstance().setAcceptCookie(true)
        val ours = { u: Uri -> val h = (u.host ?: "").lowercase(); hosts.any { h == it || h.endsWith(".$it") } }
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, req: WebResourceRequest): Boolean {
                if (ours(req.url)) return false
                if (req.url.scheme == "https" || req.url.scheme == "http") startActivity(Intent(Intent.ACTION_VIEW, req.url))
                return true
            }
        }
        web.setDownloadListener { link, ua, disposition, mime, _ ->
            val name = URLUtil.guessFileName(link, disposition, mime).replace(Regex("[\\\\/:*?\"<>|]"), "_")
            if (dir == null) return@setDownloadListener
            if (keep != null && !keep.containsMatchIn(name)) {
                Toast.makeText(this, "$name is not a schematic Java Edition can load", Toast.LENGTH_LONG).show()
                failed.add(name)
                return@setDownloadListener
            }
            Toast.makeText(this, "Downloading $name…", Toast.LENGTH_SHORT).show()
            val cookies = CookieManager.getInstance().getCookie(link)
            Thread {
                try {
                    dir.mkdirs()
                    var dest = File(dir, name)
                    var n = 1
                    val stem = name.substringBeforeLast('.'); val ext = name.substringAfterLast('.', "")
                    while (dest.exists()) dest = File(dir, if (ext.isEmpty()) "$stem-${n++}" else "$stem-${n++}.$ext")
                    val c = URL(link).openConnection() as HttpURLConnection
                    c.setRequestProperty("User-Agent", ua)
                    if (cookies != null) c.setRequestProperty("Cookie", cookies)
                    c.inputStream.use { inp -> dest.outputStream().use { inp.copyTo(it) } }
                    synchronized(saved) { saved.add(dest.absolutePath) }
                    runOnUiThread { Toast.makeText(this, "Saved ${dest.name}", Toast.LENGTH_SHORT).show() }
                } catch (e: Exception) {
                    synchronized(failed) { failed.add(name) }
                    runOnUiThread { Toast.makeText(this, "The download failed: ${e.message}", Toast.LENGTH_LONG).show() }
                }
            }.start()
        }
        setContentView(web)
        web.loadUrl(url)
    }

    @Deprecated("Back goes back in the site first")
    override fun onBackPressed() {
        if (web.canGoBack()) web.goBack() else finishWithResult()
    }

    private fun finishWithResult() {
        val data = Intent()
        synchronized(saved) { data.putStringArrayListExtra("saved", ArrayList(saved)) }
        synchronized(failed) { data.putStringArrayListExtra("failed", ArrayList(failed)) }
        setResult(RESULT_OK, data)
        finish()
    }
}
