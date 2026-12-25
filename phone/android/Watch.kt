package dev.acephos.apportd

import android.Manifest
import android.app.Activity
import android.app.ActivityManager
import android.app.AlarmManager
import android.app.Application
import android.app.Notification
import android.app.KeyguardManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.os.Build
import android.os.FileObserver
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.InetSocketAddress
import java.net.Socket
import kotlin.concurrent.thread

private const val REVIEWS = "reviews"
private const val LINE = "line"
private const val GUARD = "guard"
private const val GAMING = "gaming"
private const val MINUTE = 60_000L

private fun folder(context: Context) = File(context.filesDir, "data/apportd")

/** Whether this is the small process that only waits for reviews. */
fun watching() = runCatching { File("/proc/self/cmdline").readText().trimEnd('\u0000').endsWith(":watch") }.getOrDefault(false)

/**
 * Whether notices of changes to review can arrive, for the Rules page (phone/src/rules/bell.rs).
 * The two talk through files in the `watch` folder: `state` says `off` (Android shows no notices),
 * `naps` (it may hold them back while the phone sleeps) or `on`; `go` asks for what is missing.
 */
object Bell {
    private lateinit var app: Application
    private lateinit var dir: File
    private var observer: FileObserver? = null
    /** Set while the owner is at one of Android's questions, so the next one follows by itself. */
    private var asking = false
    private var asked = false

    fun start(app: Application) {
        this.app = app
        dir = File(folder(app), "watch").apply { mkdirs() }
        @Suppress("DEPRECATION")
        observer = object : FileObserver(dir.path, CLOSE_WRITE or MOVED_TO) {
            override fun onEvent(event: Int, path: String?) {
                if (path == "go") Handler(Looper.getMainLooper()).post { if (File(dir, "go").delete()) { asked = false; ask() } }
            }
        }.also { it.startWatching() }
    }

    private fun shown() = app.getSystemService(NotificationManager::class.java).areNotificationsEnabled()
    private fun awake() = app.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(app.packageName)

    fun look() {
        val next = File(dir, "state.new")
        next.writeText(if (!shown()) "off" else if (!awake()) "naps" else "on")
        next.renameTo(File(dir, "state"))
        if (shown()) Watch.start(app, "app")
        if (asking) { asking = false; ask() }
    }

    private fun ask() {
        val top = Updater.top ?: return
        val step = if (!shown()) "notices" else if (!awake()) "battery" else return
        // Refused: it stays as the owner left it until they ask again.
        if (asked && step == "notices") return
        asking = step == "notices"
        asked = true
        val prefs = app.getSharedPreferences("bell", Context.MODE_PRIVATE)
        when {
            step == "battery" -> open(top, Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${app.packageName}")))
            // Android asks this question twice at most; after that only its settings page helps.
            Build.VERSION.SDK_INT >= 33 && (!prefs.getBoolean("asked", false) || top.shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS)) -> {
                prefs.edit().putBoolean("asked", true).apply()
                top.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 71)
            }
            else -> open(top, Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, app.packageName))
        }
    }

    private fun open(top: Activity, page: Intent) { runCatching { top.startActivity(page) } }
}

/**
 * Tells the owner that a change to a rule or skill waits for them, that gaming went wrong or that the
 * guard of their computers noticed something, with apportd closed and the phone asleep. It holds one quiet line to apportd-server and does nothing until a word comes in;
 * four times an hour it makes sure that the line is still there. No push service is involved.
 */
class Watch : Service() {
    private class Line(val address: String) { @Volatile var socket: Socket? = null; @Volatile var heard = 0L; @Volatile var over = false }

    private val main = Handler(Looper.getMainLooper())
    private var line: Line? = null
    private var tries = 0
    private lateinit var wake: PowerManager.WakeLock
    private lateinit var notices: NotificationManager
    private var quiet = false
    private var waiting = mapOf<String, JSONObject>()
    private var happened = mapOf<String, JSONObject>()
    private val icon by lazy { drawable("notice") }
    private val iconGame by lazy { drawable("notice_game") }
    private val iconGuard by lazy { drawable("notice_guard") }
    private fun drawable(name: String) = resources.getIdentifier(name, "drawable", packageName)

    private val network = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) { main.removeCallbacks(moved); main.postDelayed(moved, 800) }
    }
    private val moved = Runnable { tries = 0; look() }
    private val screen = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != Intent.ACTION_SCREEN_ON) return reword()
            if ((line?.heard ?: 0L) < SystemClock.elapsedRealtime() - 2 * MINUTE) look()
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        running = this
        notices = getSystemService(NotificationManager::class.java)
        wake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "apportd:watch").apply { setReferenceCounted(false) }
        notices.createNotificationChannel(NotificationChannel(REVIEWS, "Changes to review", NotificationManager.IMPORTANCE_HIGH).apply {
            description = "A change to your rules or skills waits for your answer"
        })
        notices.createNotificationChannel(NotificationChannel(GUARD, "Safety of your computers", NotificationManager.IMPORTANCE_HIGH).apply {
            description = "Somebody or something new got into one of your computers, or tried to"
        })
        notices.createNotificationChannel(NotificationChannel(GAMING, "Gaming", NotificationManager.IMPORTANCE_DEFAULT).apply {
            description = "Restarting into Windows or coming back didn't work"
        })
        notices.createNotificationChannel(NotificationChannel(LINE, "Waiting for news", NotificationManager.IMPORTANCE_MIN).apply {
            description = "Lets apportd wait while it is closed. Android asks for this notice; you can hide it."
            setShowBadge(false)
        })
        val still = Notification.Builder(this, LINE).setSmallIcon(icon).setContentTitle("Waiting for news from your computer")
            .setContentText(if (Build.VERSION.SDK_INT >= 34) "You can swipe this away. It keeps waiting." else null)
            .setVisibility(Notification.VISIBILITY_SECRET).setOngoing(true).setShowWhen(false).setGroup("line").setContentIntent(page(null)).build()
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, still, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE) else startForeground(1, still)
        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(network)
        registerReceiver(screen, IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF); addAction(Intent.ACTION_USER_PRESENT) })
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // After a restart of the phone or an update the notices are gone: they come back without a sound.
        if (intent?.action == "again") quiet = true
        look()
        return START_STICKY
    }

    override fun onDestroy() {
        running = null
        runCatching { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(network) }
        runCatching { unregisterReceiver(screen) }
        drop()
        super.onDestroy()
    }

    /** Makes sure of the line: opens it, or asks for a sign of life. */
    private fun look() {
        if (!notices.areNotificationsEnabled()) { drop(); stopSelf(); return }
        val address = runCatching { File(folder(this), "address").readText().trim() }.getOrDefault("")
        if (address.isEmpty()) { drop(); again(15 * MINUTE); return }
        wake.acquire(25_000)
        val now = line
        if (now == null || now.over || now.address != address) { drop(); connect(address); again(15 * MINUTE); return }
        val asked = SystemClock.elapsedRealtime()
        thread(name = "ask") { runCatching { now.socket?.getOutputStream()?.write("P\n".toByteArray()) } }
        main.postDelayed({
            if (line === now) { if (now.heard < asked) { drop(); connect(address) } else wake.release() }
        }, 12_000)
        again(15 * MINUTE)
    }

    private fun drop() { line?.run { over = true; val s = socket; thread { runCatching { s?.close() } } }; line = null }

    private fun connect(address: String) {
        val mine = Line(address)
        line = mine
        thread(name = "line") {
            runCatching {
// The address may name another port: that one is Doom's.
                val host = if (address.count { it == ':' } == 1) address.substringBefore(':') else address
                Socket().use { s ->
                    mine.socket = s
                    s.tcpNoDelay = true
                    s.connect(InetSocketAddress(host, 7668), 12_000)
                    s.getOutputStream().write("N 2\n".toByteArray())
                    for (words in s.getInputStream().bufferedReader().lineSequence()) {
                        // Without this the phone may fall asleep again before the notice is up.
                        val news = words.startsWith("N ") || words.startsWith("F ")
                        wake.acquire(if (news) 3_000 else 300)
                        mine.heard = SystemClock.elapsedRealtime()
                        if (news) main.post { if (line === mine) { tries = 0; if (words[0] == 'N') show(words.drop(2)) else happened(words.drop(2)) } }
                    }
                }
            }
            main.post { if (line === mine) lost() }
        }
    }

    /** No line: soon again at first, then rarely. A network that comes back, the screen and the clock also try. */
    private fun lost() {
        line = null
        val wait = longArrayOf(1_000, 3_000, 10_000, 30_000, 2 * MINUTE, 5 * MINUTE).getOrElse(tries++) { 15 * MINUTE }
        if (wait <= 10_000) { wake.acquire(wait + 5_000); main.postDelayed({ if (line == null) look() }, wait) } else again(wait)
    }

    private fun again(wait: Long) {
        getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + wait,
            PendingIntent.getBroadcast(this, 1, Intent(this, Started::class.java).setAction("look"), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
    }

    private fun page(id: String?): PendingIntent {
        val open = Intent(Intent.ACTION_VIEW).setClassName(this, "dev.acephos.apportd.ApportdActivity").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            .setData(Uri.parse(if (id == null) "apportd:rules" else "apportd:review/$id"))
        return opens(open)
    }

    private fun opens(open: Intent): PendingIntent {
        return PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    /** One notice per change and version. It goes once the change is answered, wherever that was. */
    private fun show(words: String) {
        val list = runCatching { JSONArray(words) }.getOrNull() ?: return
        waiting = (0 until list.length()).map { list.getJSONObject(it) }.associate { it.getString("id") to it }
        val prefs = getSharedPreferences("told", Context.MODE_PRIVATE)
        val told = prefs.all.mapValues { it.value.toString() }
        val edit = prefs.edit()
        for ((id, c) in waiting) {
            val version = c.optString("version")
            val known = told[id] == version
            if (known && !quiet) continue
            if (!known) notices.cancel(id, 2)
            tell(c, known, told[id] != null && !known)
            edit.putString(id, version)
        }
        for (id in told.keys - waiting.keys) { notices.cancel(id, 2); edit.remove(id) }
        edit.apply()
        quiet = false
    }

    /** What the change is about stays off a locked screen, also when that one shows everything else. */
    private fun tell(change: JSONObject, silent: Boolean, newer: Boolean, at: Long = System.currentTimeMillis()) {
        val id = change.getString("id")
        val open = !getSystemService(KeyguardManager::class.java).isKeyguardLocked && getSystemService(PowerManager::class.java).isInteractive
        val b = Notification.Builder(this, REVIEWS).setSmallIcon(icon).setContentIntent(page(id)).setShowWhen(true).setWhen(at)
            .setCategory(Notification.CATEGORY_MESSAGE).setGroup("reviews").setVisibility(Notification.VISIBILITY_PUBLIC)
        if (open) b.setContentTitle(change.optString("title").ifEmpty { "A change" }).setContentText(if (newer) "A new version waits for your review" else "Waits for your review")
        else b.setContentTitle(if (newer) "A new version waits for your review" else "A change waits for your review")
        // Silent, by saying that a summary sounds for it, which there isn't.
        if (silent) b.setGroupAlertBehavior(Notification.GROUP_ALERT_SUMMARY)
        notices.notify(id, 2, b.build())
    }

    /** Whether the owner looks at apportd right now: what went wrong with gaming is said there. */
    private fun looking() = getSystemService(PowerManager::class.java).isInteractive && getSystemService(ActivityManager::class.java).runningAppProcesses.orEmpty()
        .any { it.processName == packageName && it.importance == ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND }

    /** One notice for each thing that happened; what is no longer so goes again. */
    private fun happened(words: String) {
        val list = runCatching { JSONArray(words) }.getOrNull() ?: return
        happened = (0 until list.length()).map { list.getJSONObject(it) }.associateBy { it.getString("id") }
        val prefs = getSharedPreferences("happened", Context.MODE_PRIVATE)
        val edit = prefs.edit()
        // The first time, what is over already is no news.
        val first = !prefs.getBoolean("begun", false)
        edit.putBoolean("begun", true)
        for ((id, what) in happened) {
            if (prefs.contains(id)) continue
            edit.putString(id, what.optString("kind"))
            val old = System.currentTimeMillis() / 1000 - what.optLong("at") > 3600
            if (first && old || what.optString("kind") == "game" && looking()) continue
            say(what, false)
        }
        for (id in prefs.all.keys - happened.keys - "begun") {
            if (prefs.all[id] == "game") notices.cancel(id, 3)
            edit.remove(id)
        }
        edit.apply()
    }

    /** Its words are from outside, so they are only ever text; what it is about stays off a locked screen. */
    private fun say(what: JSONObject, silent: Boolean) {
        val game = what.optString("kind") == "game"
        val open = !getSystemService(KeyguardManager::class.java).isKeyguardLocked && getSystemService(PowerManager::class.java).isInteractive
        val page = Intent(Intent.ACTION_VIEW).setClassName(this, "dev.acephos.apportd.ApportdActivity").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            .setData(Uri.parse(if (game) "apportd:game" else "apportd:machines"))
        val b = Notification.Builder(this, if (game) GAMING else GUARD).setSmallIcon(if (game) iconGame else iconGuard).setContentIntent(opens(page)).setAutoCancel(true)
            .setShowWhen(true).setWhen(what.optLong("at") * 1000).setVisibility(Notification.VISIBILITY_PUBLIC).setGroup(if (game) "gaming" else "guard")
        if (open) b.setContentTitle(what.optString("title")).setContentText(what.optString("text")).setStyle(Notification.BigTextStyle().bigText(what.optString("text")))
        else b.setContentTitle(if (game) "Gaming didn't work out" else "Your computers' guard noticed something")
        if (silent) b.setGroupAlertBehavior(Notification.GROUP_ALERT_SUMMARY)
        notices.notify(what.getString("id"), 3, b.build())
    }

    /** The screen was locked or opened: the notices still there change their words. */
    private fun reword() {
        for (n in notices.activeNotifications) {
            val tag = n.tag ?: continue
            waiting[tag]?.let { tell(it, true, false, n.notification.`when`) } ?: happened[tag]?.let { say(it, true) }
        }
    }

    companion object {
        private var running: Watch? = null

        fun check(context: Context) { running?.look() ?: start(context, "clock") }

        fun start(context: Context, why: String) {
            runCatching { context.startForegroundService(Intent(context, Watch::class.java).setAction(why)) }
        }
    }
}

/** Starts the wait again after the phone was restarted or apportd was updated, and passes on the clock. */
class Started : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == "look") return Watch.check(context)
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        if (context.getSystemService(NotificationManager::class.java).areNotificationsEnabled()) Watch.start(context, "again")
    }
}
