package com.redstonelauncher.app

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.os.Process
import android.view.Gravity
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.NotificationCompat
import net.kdt.pojavlaunch.Architecture
import net.kdt.pojavlaunch.Tools
import net.kdt.pojavlaunch.multirt.MultiRTUtils
import net.kdt.pojavlaunch.prefs.LauncherPreferences
import net.kdt.pojavlaunch.utils.JREUtils
import java.io.File

/**
 * `java <args>` for the backend, where the desktop starts Java as a program:
 * a server, or a Forge/NeoForge installer (crates/redstone-core/src/servers.rs).
 * A phone cannot start a program from the app's storage, so Java runs inside
 * a process of the app's own, through Amethyst, as the game does: one process
 * per run (Amethyst's Java leaves its process when it is done), three slots.
 *
 * The process says its id in a file; the backend follows it from there as a
 * server running on its own: its log read as it is written, its commands
 * over RCON, stopped by RCON or by ending the process.
 */
object JavaRun {
    const val SLOTS = 3

    fun pidFile(ctx: Context, slot: Int) = File(ctx.filesDir, "javarun-$slot.pid")

    /** A slot whose process is not running. */
    fun freeSlot(ctx: Context): Int? = (1..SLOTS).firstOrNull { slot ->
        val pid = pidFile(ctx, slot).takeIf { it.isFile }?.readText()?.trim()?.toIntOrNull()
        pid == null || !File("/proc/$pid").exists()
    }

    fun activityFor(slot: Int): Class<*> = when (slot) { 1 -> JavaRun1::class.java; 2 -> JavaRun2::class.java; else -> JavaRun3::class.java }
    fun keepFor(slot: Int): Class<*> = when (slot) { 1 -> JavaKeep1::class.java; 2 -> JavaKeep2::class.java; else -> JavaKeep3::class.java }
}

/** Runs one Java, then goes with its process. Steps aside at once: the launcher stays in front. */
open class JavaRunActivity(private val slot: Int) : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dir = intent.getStringExtra("dir") ?: return finish()
        val args = intent.getStringArrayExtra("args")?.toList() ?: return finish()
        val runtime = intent.getStringExtra("runtime") ?: return finish()
        val ram = intent.getIntExtra("ram", 2048)
        val title = intent.getStringExtra("title") ?: ""
        setContentView(TextView(this).apply {
            text = getString(R.string.javarun_running, title)
            gravity = Gravity.CENTER
            setPadding(48, 48, 48, 48)
        })
        // Kept alive while it runs in the back, as a server must be.
        val keep = Intent(this, JavaRun.keepFor(slot)).putExtra("title", title)
        if (Build.VERSION.SDK_INT >= 26) startForegroundService(keep) else startService(keep)
        JavaRun.pidFile(this, slot).writeText(Process.myPid().toString())
        Thread({
            try {
                LauncherPreferences.loadPreferences(applicationContext)
                Tools.DEVICE_ARCHITECTURE = Architecture.getDeviceArchitecture()
                LauncherPreferences.PREF_RAM_ALLOCATION = ram
                JREUtils.launchJavaVM(this, MultiRTUtils.forceReread(runtime), File(dir), args, "")
            } catch (e: Throwable) {
                File(dir, "javarun-error.txt").writeText(e.stackTraceToString())
            }
            Process.killProcess(Process.myPid())
        }, "JavaRun").start()
        moveTaskToBack(true)
    }
}

class JavaRun1 : JavaRunActivity(1)
class JavaRun2 : JavaRunActivity(2)
class JavaRun3 : JavaRunActivity(3)

/** The notification that keeps a run's process going; "Stop" ends it. */
open class JavaKeep(private val slot: Int) : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.getBooleanExtra("kill", false) == true) {
            stopSelf()
            Process.killProcess(Process.myPid())
            return START_NOT_STICKY
        }
        Tools.buildNotificationChannel(applicationContext)
        val title = intent?.getStringExtra("title") ?: ""
        val kill = PendingIntent.getService(this, 100 + slot, Intent(this, JavaRun.keepFor(slot)).putExtra("kill", true), PendingIntent.FLAG_IMMUTABLE)
        val open = PendingIntent.getActivity(this, 200 + slot, Intent(this, MainActivity::class.java).setFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT), PendingIntent.FLAG_IMMUTABLE)
        val n: Notification = NotificationCompat.Builder(this, getString(net.kdt.pojavlaunch.R.string.notif_channel_id))
            .setContentTitle(getString(R.string.javarun_running, title))
            .setContentIntent(open)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, getString(R.string.javarun_stop), kill)
            .setSmallIcon(net.kdt.pojavlaunch.R.drawable.notif_icon)
            .setSilent(true)
            .build()
        if (Build.VERSION.SDK_INT >= 29) startForeground(9100 + slot, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MANIFEST)
        else startForeground(9100 + slot, n)
        return START_NOT_STICKY
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Swiped away from the recent apps: the run's task, not the launcher's.
        stopSelf()
        Process.killProcess(Process.myPid())
    }
}

class JavaKeep1 : JavaKeep(1)
class JavaKeep2 : JavaKeep(2)
class JavaKeep3 : JavaKeep(3)

/**
 * Servers running as the launcher's own programs (Java started through
 * Android's loader, see src-tauri/src/android.rs): they are children of the
 * launcher's process, so the launcher is kept alive while there are any.
 */
class ServerKeep : Service() {
    companion object {
        fun set(ctx: Context, count: Int) {
            val i = Intent(ctx, ServerKeep::class.java).putExtra("count", count)
            if (count <= 0) { ctx.stopService(i); return }
            if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val count = intent?.getIntExtra("count", 1) ?: 1
        Tools.buildNotificationChannel(applicationContext)
        val open = PendingIntent.getActivity(this, 300, Intent(this, MainActivity::class.java).setFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT), PendingIntent.FLAG_IMMUTABLE)
        val n: Notification = NotificationCompat.Builder(this, getString(net.kdt.pojavlaunch.R.string.notif_channel_id))
            .setContentTitle(resources.getQuantityString(R.plurals.servers_running, count, count))
            .setContentIntent(open)
            .setSmallIcon(net.kdt.pojavlaunch.R.drawable.notif_icon)
            .setOngoing(true)
            .setSilent(true)
            .build()
        if (Build.VERSION.SDK_INT >= 29) startForeground(9200, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MANIFEST)
        else startForeground(9200, n)
        return START_NOT_STICKY
    }
}
