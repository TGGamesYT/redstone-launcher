package com.redstonelauncher.app

import android.app.Activity
import android.content.Intent
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import app.tauri.plugin.JSObject
import android.provider.DocumentsContract
import net.kdt.pojavlaunch.Architecture
import net.kdt.pojavlaunch.CustomControlsActivity
import net.kdt.pojavlaunch.JMinecraftVersionList
import net.kdt.pojavlaunch.multirt.MultiRTUtils
import net.kdt.pojavlaunch.MainActivity
import net.kdt.pojavlaunch.NewJREUtil
import net.kdt.pojavlaunch.PojavApplication
import net.kdt.pojavlaunch.PojavProfile
import net.kdt.pojavlaunch.Tools
import net.kdt.pojavlaunch.prefs.LauncherPreferences
import net.kdt.pojavlaunch.tasks.AsyncAssetManager
import net.kdt.pojavlaunch.value.MinecraftAccount
import net.kdt.pojavlaunch.value.launcherprofiles.LauncherProfiles
import net.kdt.pojavlaunch.value.launcherprofiles.MinecraftProfile
import org.json.JSONObject
import java.io.File
import java.util.concurrent.ThreadPoolExecutor

@InvokeArg
class GameAccount {
    var username: String = "Player"
    var uuid: String = "00000000-0000-0000-0000-000000000000"
    var accessToken: String = "0"
    var xuid: String = ""
    var microsoft: Boolean = false
}

@InvokeArg
class LaunchArgs {
    var name: String = ""
    var versionId: String = ""
    var dataDir: String = ""
    var gameDir: String = ""
    var gameDirRel: String = ""
    var assetsDir: String = ""
    var javaArgs: String = ""
    var ramMb: Int = 0
    var account: GameAccount = GameAccount()
}

@InvokeArg
class OpenPathArgs {
    var path: String = ""
}

@InvokeArg
class PrefArgs {
    var key: String = ""
    var type: String = ""
    var value: Any? = null
}

@InvokeArg
class ActionArgs {
    var name: String = ""
    var path: String? = null
}

@InvokeArg
class JavaHomeArgs {
    var major: Int = 21
}

@InvokeArg
class KeepArgs {
    var count: Int = 0
}

@InvokeArg
class RunJavaArgs {
    var dir: String = ""
    var args: Array<String> = arrayOf()
    var major: Int = 21
    var ram: Int = 2048
    var title: String = ""
}

/**
 * Hands a game the Rust backend has made ready to Amethyst (the continuation
 * of PojavLauncher, built into this app), which runs it: its Java for
 * Android, its renderers and its touch controls. See src-tauri/src/android.rs.
 */
@TauriPlugin
class AmethystPlugin(private val activity: Activity) : Plugin(activity) {

    @Command
    fun launch(invoke: Invoke) {
        val a = invoke.parseArgs(LaunchArgs::class.java)
        Thread {
            try {
                start(a)
                invoke.resolve()
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            }
        }.start()
    }

    /**
     * A folder or file shown in the phone's Files app (or whatever opens it),
     * through Amethyst's document provider, which is part of this app: the
     * same way Amethyst opens its own folders.
     */
    @Command
    fun openPath(invoke: Invoke) {
        val a = invoke.parseArgs(OpenPathArgs::class.java)
        try {
            Tools.openPath(activity, File(a.path), false)
            invoke.resolve()
        } catch (e: Throwable) {
            invoke.reject(e.message ?: e.toString())
        }
    }

    /** Amethyst's settings, for the launcher's Settings page (AmethystSettings.kt). */
    @Command
    fun prefs(invoke: Invoke) {
        Thread {
            try {
                invoke.resolve(AmethystSettings.describe(activity))
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            }
        }.start()
    }

    @Command
    fun setPref(invoke: Invoke) {
        val a = invoke.parseArgs(PrefArgs::class.java)
        try {
            AmethystSettings.set(activity.applicationContext, a.key, a.type, a.value)
            invoke.resolve()
        } catch (e: Throwable) {
            invoke.reject(e.message ?: e.toString())
        }
    }

    /**
     * What Amethyst's own launcher has buttons for: editing the on-screen
     * controls, importing a layout, sharing the game's log, and running a
     * .jar (a mod installer) on its Java with a screen of its own.
     */
    @Command
    fun action(invoke: Invoke) {
        val a = invoke.parseArgs(ActionArgs::class.java)
        try {
            val ctx = activity.applicationContext
            LauncherPreferences.loadPreferences(ctx)
            when (a.name) {
                "editControls" -> activity.startActivity(Intent(activity, CustomControlsActivity::class.java))
                "importControls" -> {
                    val src = File(a.path ?: throw IllegalArgumentException("No file"))
                    val dir = File(Tools.CTRLMAP_PATH).also { it.mkdirs() }
                    var name = src.nameWithoutExtension.replace(Regex("[^A-Za-z0-9 _.-]"), "_").ifBlank { "layout" }
                    var dest = File(dir, "$name.json")
                    var n = 2
                    while (dest.exists()) { dest = File(dir, "$name ($n).json"); n++ }
                    src.copyTo(dest)
                    invoke.resolve(JSObject().put("path", dest.absolutePath))
                    return
                }
                "shareLog" -> {
                    val log = File(Tools.DIR_GAME_HOME, "latestlog.txt")
                    if (!log.isFile) throw IllegalStateException("No game has been played yet")
                    Tools.shareLog(activity)
                }
                "runJar" -> {
                    val jar = File(a.path ?: throw IllegalArgumentException("No file"))
                    prepare()
                    val uri = DocumentsContract.buildDocumentUri(activity.getString(net.kdt.pojavlaunch.R.string.storageProviderAuthorities), jar.absolutePath)
                    Tools.launchModInstaller(activity, uri)
                }
                "openGameFolder" -> Tools.openPath(activity, File(Tools.DIR_GAME_HOME), false)
                else -> throw IllegalArgumentException("Unknown action ${a.name}")
            }
            invoke.resolve()
        } catch (e: Throwable) {
            invoke.reject(e.message ?: e.toString())
        }
    }

    /**
     * Where the Java for a major version is (fetched by Amethyst first if it
     * has none), for the backend to run it as a program: its folder and the
     * version it is.
     */
    @Command
    fun javaHome(invoke: Invoke) {
        val a = invoke.parseArgs(JavaHomeArgs::class.java)
        Thread {
            try {
                prepare()
                val name = javaFor(a.major)
                val rt = MultiRTUtils.forceReread(name)
                invoke.resolve(JSObject().put("home", MultiRTUtils.getRuntimeHome(name).absolutePath).put("version", rt.javaVersion))
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            }
        }.start()
    }

    /** Servers running as the app's own programs: the notification that keeps the app alive meanwhile. */
    @Command
    fun keepServers(invoke: Invoke) {
        val a = invoke.parseArgs(KeepArgs::class.java)
        try {
            ServerKeep.set(activity.applicationContext, a.count)
            invoke.resolve()
        } catch (e: Throwable) {
            invoke.reject(e.message ?: e.toString())
        }
    }

    /** `java <args>` in a folder, in a process of its own (JavaRun.kt): its process id. */
    @Command
    fun runJava(invoke: Invoke) {
        val a = invoke.parseArgs(RunJavaArgs::class.java)
        Thread {
            try {
                val ctx = activity.applicationContext
                prepare()
                val runtime = javaFor(a.major)
                val slot = JavaRun.freeSlot(ctx) ?: throw IllegalStateException("Three servers are running already")
                val pidFile = JavaRun.pidFile(ctx, slot)
                pidFile.delete()
                activity.startActivity(Intent(activity, JavaRun.activityFor(slot))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    .putExtra("dir", a.dir).putExtra("args", a.args).putExtra("runtime", runtime)
                    .putExtra("ram", a.ram).putExtra("title", a.title))
                val deadline = System.currentTimeMillis() + 30_000
                var pid: Int? = null
                while (pid == null && System.currentTimeMillis() < deadline) {
                    Thread.sleep(150)
                    pid = pidFile.takeIf { it.isFile }?.readText()?.trim()?.toIntOrNull()
                }
                if (pid == null) throw IllegalStateException("Java did not start")
                invoke.resolve(JSObject().put("pid", pid))
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            }
        }.start()
    }

    private fun prepare() {
        val ctx = activity.applicationContext
        LauncherPreferences.loadPreferences(ctx)
        Tools.DEVICE_ARCHITECTURE = Architecture.getDeviceArchitecture()
        AsyncAssetManager.unpackRuntime(ctx.assets)
        AsyncAssetManager.unpackSingleFiles(ctx)
        AsyncAssetManager.unpackComponents(ctx)
        waitForAmethyst()
    }

    // The Java (of those Amethyst carries or has fetched) nearest above a major
    // version. Amethyst chooses it for the current game profile, so that
    // profile's own choice is put back after.
    private fun javaFor(major: Int): String {
        LauncherProfiles.load()
        val before = LauncherProfiles.getCurrentProfile().javaDir
        val v = JMinecraftVersionList.Version()
        v.javaVersion = JMinecraftVersionList.JavaVersionInfo().also { it.component = "java-runtime"; it.majorVersion = major }
        val ok = NewJREUtil.installNewJreIfNeeded(activity, v)
        LauncherProfiles.load()
        LauncherProfiles.getCurrentProfile().javaDir = before
        LauncherProfiles.write()
        if (!ok) throw IllegalStateException("Amethyst has no Java $major on this phone")
        return MultiRTUtils.getNearestJreName(major) ?: throw IllegalStateException("Amethyst has no Java $major on this phone")
    }

    private fun start(a: LaunchArgs) {
        val ctx = activity.applicationContext
        // Where this launch's files are, for every process Amethyst runs in
        // (RedstoneBridge reads it).
        val data = ctx.filesDir.parentFile!!
        File(data, "redstone-launch.json").writeText(JSONObject()
            .put("dataDir", a.dataDir).put("gameDir", a.gameDir).put("assetsDir", a.assetsDir).toString())
        LauncherPreferences.loadPreferences(ctx)
        Tools.DEVICE_ARCHITECTURE = Architecture.getDeviceArchitecture()

        // Its own parts: the bundled Java 8, LWJGL for Android, and the rest.
        AsyncAssetManager.unpackRuntime(ctx.assets)
        AsyncAssetManager.unpackSingleFiles(ctx)
        AsyncAssetManager.unpackComponents(ctx)
        waitForAmethyst()

        // The instance, as the profile Amethyst starts.
        LauncherProfiles.load()
        val p = MinecraftProfile()
        p.name = a.name
        p.lastVersionId = a.versionId
        p.gameDir = a.gameDirRel
        if (a.javaArgs.isNotBlank()) p.javaArgs = a.javaArgs
        // The renderer chosen in the launcher's settings; none: Amethyst picks.
        p.pojavRendererName = LauncherPreferences.DEFAULT_PREF.getString(AmethystSettings.RENDERER, "")?.ifBlank { null }
        LauncherProfiles.mainProfileJson.profiles["redstone"] = p
        LauncherProfiles.write()
        val prefs = LauncherPreferences.DEFAULT_PREF.edit()
            .putString(LauncherPreferences.PREF_KEY_CURRENT_PROFILE, "redstone")
        if (a.ramMb > 0) prefs.putInt("allocation", a.ramMb)
        prefs.commit()

        // Who plays. The launcher has refreshed the sign-in already.
        val acc = MinecraftAccount()
        acc.username = a.account.username
        acc.profileId = a.account.uuid
        acc.accessToken = a.account.accessToken
        acc.clientToken = "0"
        acc.isMicrosoft = a.account.microsoft
        acc.xuid = a.account.xuid
        acc.expiresAt = System.currentTimeMillis() + 23L * 60 * 60 * 1000
        acc.save()
        PojavProfile.getPrefs(ctx).edit().putString("file", acc.username).commit()

        // The Java this version needs, from what Amethyst carries.
        val version = Tools.getVersionInfo(a.versionId)
        if (!NewJREUtil.installNewJreIfNeeded(activity, version)) {
            throw IllegalStateException("Amethyst has no Java for Minecraft ${a.versionId} on this phone")
        }

        activity.startActivity(Intent(activity, MainActivity::class.java)
            .putExtra(MainActivity.INTENT_MINECRAFT_VERSION, a.versionId))
    }

    // Amethyst unpacks on its own executor; the game cannot start until that is done.
    private fun waitForAmethyst() {
        val ex = PojavApplication.sExecutorService as ThreadPoolExecutor
        Thread.sleep(200)
        val deadline = System.currentTimeMillis() + 5 * 60 * 1000
        while ((ex.activeCount > 0 || ex.queue.isNotEmpty()) && System.currentTimeMillis() < deadline) Thread.sleep(150)
    }
}
