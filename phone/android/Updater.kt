package dev.acephos.apportd

import android.app.Activity
import android.app.Application
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.FileObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.widget.Toast
import java.io.File
import kotlin.concurrent.thread

/** Starts the updater with the app. */
class App : Application() {
    override fun onCreate() {
        super.onCreate()
        if (watching()) return
        Radio.start(this)
        Bell.start(this)
        Updater.start(this)
    }
}

/**
 * Keeps the Wi-Fi radio from napping between packets while apportd is on screen, so a tap leaves
 * and its answer arrives at once. Let go as soon as another app or the lock screen is in front.
 */
object Radio {
    private var lock: WifiManager.WifiLock? = null

    fun start(app: Application) {
        @Suppress("DEPRECATION")
        val mode = if (Build.VERSION.SDK_INT >= 29) WifiManager.WIFI_MODE_FULL_LOW_LATENCY else WifiManager.WIFI_MODE_FULL_HIGH_PERF
        lock = (app.getSystemService(Context.WIFI_SERVICE) as? WifiManager)?.createWifiLock(mode, "apportd")
            ?.apply { setReferenceCounted(false) }
    }

    fun awake(on: Boolean) {
        runCatching { lock?.run { if (on) acquire() else release() } }
    }
}

/**
 * Installs the APK apportd's Rust side downloaded and checked (phone/src/update.rs). The two talk
 * through files in the `update` folder: `go` asks for the install, `status` says how it stands,
 * `waiting` means the user is at Android's "Allow from this source" switch.
 */
object Updater : Application.ActivityLifecycleCallbacks {
    private lateinit var app: Application
    private lateinit var dir: File
    /** Kept, since an observer that is collected stops watching. */
    private var observer: FileObserver? = null
    var top: Activity? = null
        private set
    /** The install under way; what Android says of an earlier, replaced one is not news. */
    @Volatile var session = -1
    private val main = Handler(Looper.getMainLooper())

    fun start(app: Application) {
        this.app = app
        dir = File(app.filesDir, "data/apportd/update")
        dir.mkdirs()
        app.registerActivityLifecycleCallbacks(this)
        watch()
    }

    private fun watch() {
        observer?.stopWatching()
        dir.mkdirs()
        @Suppress("DEPRECATION")
        observer = object : FileObserver(dir.path, MOVED_TO or DELETE_SELF) {
            override fun onEvent(event: Int, path: String?) {
                if (event and DELETE_SELF != 0) main.post { watch() }
                if (path == "go") main.post { begin() }
            }
        }.also { it.startWatching() }
        if (File(dir, "go").exists()) begin()
    }

    fun say(words: String) {
        val next = File(dir, "status.new")
        next.writeText(words)
        next.renameTo(File(dir, "status"))
    }

    private fun begin() {
        if (!File(dir, "go").delete()) return
        if (app.packageManager.canRequestPackageInstalls()) return install()
        File(dir, "waiting").writeText("")
        say("allow")
        open(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${app.packageName}")))
        // Seen on top of Android's page, which covers apportd's own words.
        Toast.makeText(app, "Turn this on once, then go back to apportd", Toast.LENGTH_LONG).show()
    }

    fun open(intent: Intent) {
        try {
            top?.startActivity(intent) ?: app.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (e: RuntimeException) {
            File(dir, "waiting").delete()
            say("failed Android wouldn't open its own page for this (${e.message}).")
        }
    }

    /** Back in apportd: carries on by itself when the switch is on, else its page keeps asking. */
    private fun back() {
        val waiting = File(dir, "waiting")
        if (!waiting.exists() || !app.packageManager.canRequestPackageInstalls()) return
        waiting.delete()
        install()
    }

    private fun install() {
        say("installing")
        thread(name = "update") {
            try {
                val apk = File(dir, "apportd.apk")
                val installer = app.packageManager.packageInstaller
                session = -2
                installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                params.setAppPackageName(app.packageName)
                params.setSize(apk.length())
                if (Build.VERSION.SDK_INT >= 31) {
                    params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                }
                val id = installer.createSession(params)
                session = id
                installer.openSession(id).use { writing ->
                    writing.openWrite("apportd.apk", 0, apk.length()).use { out ->
                        apk.inputStream().use { it.copyTo(out, 1 shl 16) }
                        writing.fsync(out)
                    }
                    // Android fills in how it went, so the intent must be changeable.
                    val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                    // Without a question from Android, apportd is closed at once: time to read its page.
                    Thread.sleep(2000)
                    writing.commit(PendingIntent.getBroadcast(app, id, Intent(app, InstallResult::class.java), flags).intentSender)
                }
            } catch (e: Exception) {
                say("failed Android couldn't take the update (${e.message}).")
            }
        }
    }

    override fun onActivityResumed(activity: Activity) {
        top = activity
        Radio.awake(true)
        Bell.look()
        MusicSession.ensure(app)
        back()
    }
    override fun onActivityPaused(activity: Activity) = Radio.awake(false)
    override fun onActivityDestroyed(activity: Activity) { if (top === activity) top = null }
    override fun onActivityCreated(activity: Activity, saved: Bundle?) {}
    override fun onActivityStarted(activity: Activity) {}
    override fun onActivityStopped(activity: Activity) {}
    override fun onActivitySaveInstanceState(activity: Activity, out: Bundle) {}
}

/** How the install stands, from Android. */
class InstallResult : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val about = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1)
        if (Updater.session != -1 && about != Updater.session) return
        val why = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val question = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
                Updater.say("confirm")
                Updater.open(question)
            }
            PackageInstaller.STATUS_SUCCESS -> {}
            PackageInstaller.STATUS_FAILURE_ABORTED -> Updater.say("cancelled")
            PackageInstaller.STATUS_FAILURE_STORAGE -> Updater.say("failed There isn't enough free space on this phone.")
            PackageInstaller.STATUS_FAILURE_BLOCKED -> Updater.say("failed This phone blocked the install.")
            PackageInstaller.STATUS_FAILURE_CONFLICT -> Updater.say("failed The new version clashes with the one installed ($why).")
            PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> Updater.say("failed The new version doesn't fit this phone ($why).")
            else -> Updater.say("failed Android refused the update ($why).")
        }
    }
}

/** Runs in the new version right after an update: opens apportd again. Android 10 and later refuse. */
class Replaced : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        runCatching { context.startActivity(open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }
}
