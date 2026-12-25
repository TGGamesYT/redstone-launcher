package com.redstonelauncher.app

import android.app.Activity
import android.content.Intent
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import net.kdt.pojavlaunch.Architecture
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
