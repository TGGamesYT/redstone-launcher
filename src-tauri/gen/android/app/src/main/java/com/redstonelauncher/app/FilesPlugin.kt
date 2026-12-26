package com.redstonelauncher.app

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.provider.Settings
import androidx.activity.result.ActivityResult
import androidx.core.app.ActivityCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class PickArgs {
    var multiple: Boolean = false
    var folder: Boolean = false
}

@InvokeArg
class SaveArgs {
    var name: String = "file"
}

@InvokeArg
class FinishArgs {
    var path: String = ""
    var uri: String = ""
}

/**
 * The phone's file, folder and save pickers, for the Rust backend, which
 * works with paths (src-tauri/src/android.rs):
 *
 *  - files: picked with the system picker and copied into the app's cache,
 *    so the backend reads a path of its own;
 *  - a folder: picked with the system picker and turned into its real path
 *    on the device's storage, which the app can use once it has been allowed
 *    to manage files (asked for the first time a folder is picked);
 *  - saving: the place picked with the system picker is remembered, the
 *    backend writes to a file in the cache, and `finish` copies it there.
 */
@TauriPlugin
class FilesPlugin(private val activity: Activity) : Plugin(activity) {

    @Command
    fun pick(invoke: Invoke) {
        val a = invoke.parseArgs(PickArgs::class.java)
        if (a.folder) {
            withFileAccess(invoke) { startActivityForResult(invoke, Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), "folderResult") }
            return
        }
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, a.multiple)
        }
        startActivityForResult(invoke, intent, "filesResult")
    }

    @Command
    fun save(invoke: Invoke) {
        val a = invoke.parseArgs(SaveArgs::class.java)
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "application/octet-stream"
            putExtra(Intent.EXTRA_TITLE, a.name)
        }
        startActivityForResult(invoke, intent, "saveResult")
    }

    /** The backend has written the file: into the place that was picked. */
    @Command
    fun finish(invoke: Invoke) {
        val a = invoke.parseArgs(FinishArgs::class.java)
        Thread {
            try {
                val from = File(a.path)
                activity.contentResolver.openOutputStream(Uri.parse(a.uri), "wt")!!.use { out -> from.inputStream().use { it.copyTo(out) } }
                from.delete()
                invoke.resolve()
            } catch (e: Exception) {
                invoke.reject("Could not save it there: ${e.message}")
            }
        }.start()
    }

    // ── Results ──────────────────────────────────────────────────────────

    @ActivityCallback
    fun filesResult(invoke: Invoke, result: ActivityResult) {
        val data = result.data
        if (result.resultCode != Activity.RESULT_OK || data == null) { done(invoke, emptyList()); return }
        val uris = mutableListOf<Uri>()
        data.clipData?.let { c -> for (i in 0 until c.itemCount) uris.add(c.getItemAt(i).uri) }
        if (uris.isEmpty()) data.data?.let { uris.add(it) }
        Thread {
            try {
                val dir = File(activity.cacheDir, "picked/${System.currentTimeMillis()}").apply { mkdirs() }
                val paths = uris.map { u ->
                    val dest = File(dir, safeName(displayName(u)))
                    activity.contentResolver.openInputStream(u)!!.use { inp -> dest.outputStream().use { inp.copyTo(it) } }
                    dest.absolutePath
                }
                done(invoke, paths)
            } catch (e: Exception) {
                invoke.reject("Could not read that file: ${e.message}")
            }
        }.start()
    }

    @ActivityCallback
    fun folderResult(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null) { done(invoke, emptyList()); return }
        val path = treePath(uri)
        if (path == null) { invoke.reject("That folder is not on this device's storage. Pick one in the phone's own storage or SD card."); return }
        done(invoke, listOf(path))
    }

    @ActivityCallback
    fun saveResult(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null) { invoke.resolve(JSObject()); return }
        val dir = File(activity.cacheDir, "saving/${System.currentTimeMillis()}").apply { mkdirs() }
        val ret = JSObject()
        ret.put("uri", uri.toString())
        ret.put("path", File(dir, safeName(displayName(uri))).absolutePath)
        invoke.resolve(ret)
    }

    @ActivityCallback
    fun accessResult(invoke: Invoke, result: ActivityResult) {
        if (hasFileAccess()) { startActivityForResult(invoke, Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), "folderResult"); return }
        invoke.reject("Redstone Launcher needs to be allowed to manage files to use a folder. Allow it in the settings page that opened, then pick the folder again.")
    }

    // ── Helpers ──────────────────────────────────────────────────────────

    private fun done(invoke: Invoke, paths: List<String>) {
        val arr = JSArray()
        paths.forEach { arr.put(it) }
        val ret = JSObject()
        ret.put("paths", arr)
        invoke.resolve(ret)
    }

    private fun hasFileAccess(): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) Environment.isExternalStorageManager()
        else ActivityCompat.checkSelfPermission(activity, Manifest.permission.WRITE_EXTERNAL_STORAGE) == android.content.pm.PackageManager.PERMISSION_GRANTED

    /** A folder is used by its path, which needs the "manage files" access. */
    private fun withFileAccess(invoke: Invoke, then: () -> Unit) {
        if (hasFileAccess()) { then(); return }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val intent = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:${activity.packageName}"))
            startActivityForResult(invoke, intent, "accessResult")
        } else {
            ActivityCompat.requestPermissions(activity, arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE), 7301)
            invoke.reject("Allow Redstone Launcher to use your files, then pick the folder again.")
        }
    }

    /** content://…/tree/primary:Games/x -> /storage/emulated/0/Games/x */
    private fun treePath(uri: Uri): String? {
        if (uri.authority != "com.android.externalstorage.documents") return null
        val id = DocumentsContract.getTreeDocumentId(uri) ?: return null
        val volume = id.substringBefore(':')
        val rel = id.substringAfter(':', "")
        val root = if (volume.equals("primary", true)) Environment.getExternalStorageDirectory().absolutePath else "/storage/$volume"
        return if (rel.isEmpty()) root else "$root/$rel"
    }

    private fun displayName(u: Uri): String {
        try {
            activity.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) { val n = c.getString(0); if (!n.isNullOrBlank()) return n }
            }
        } catch (_: Exception) { }
        return u.lastPathSegment?.substringAfterLast('/') ?: "file"
    }

    private fun safeName(n: String): String = n.replace(Regex("[\\\\/:*?\"<>|\\u0000-\\u001f]"), "_").ifBlank { "file" }
}
