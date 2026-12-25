package dev.acephos.apportd

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.VolumeProvider
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.view.KeyEvent
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URLEncoder
import kotlin.concurrent.thread

private const val MUSIC_CH = "music_playback"
private const val MUSIC_NOTIF_ID = 42
private const val MUSIC_PORT = 7670
private const val YT_PORT = 7671

/**
 * Activity subclass so hardware Volume Up / Volume Down buttons directly adjust omace / acephos
 * speaker volume whenever Music or YouTube is active or playing — even while the app is open in
 * foreground (where Android otherwise routes volume keys to the phone's own media stream).
 */
class ApportdActivity : dev.rune.RuneActivity() {
    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        val delta = when (keyCode) {
            KeyEvent.KEYCODE_VOLUME_UP -> 5
            KeyEvent.KEYCODE_VOLUME_DOWN -> -5
            else -> return super.onKeyDown(keyCode, event)
        }
        if (MusicSession.handleHardwareVolume(this, delta)) {
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent?): Boolean {
        if ((keyCode == KeyEvent.KEYCODE_VOLUME_UP || keyCode == KeyEvent.KEYCODE_VOLUME_DOWN)
            && MusicSession.wantsHardwareVolume(this)
        ) {
            return true
        }
        return super.onKeyUp(keyCode, event)
    }
}

/**
 * Lock-screen & notification media controls + hardware volume buttons controlling omace's speaker
 * while music is playing on omace.
 */
class MusicSession : Service() {
    private val main = Handler(Looper.getMainLooper())
    private var session: MediaSession? = null
    private var volumeProvider: VolumeProvider? = null
    @Volatile private var socket: Socket? = null
    @Volatile private var alive = true
    @Volatile var isActivePlayback = false
        private set
    private var currentVol = 50
    private var lastArtUrl = ""
    private var lastArtBmp: Bitmap? = null
    private var lastState: JSONObject? = null
    private var inForeground = false
    private val idleStop = Runnable { releaseSessionAndStop() }

    private val smallIcon by lazy {
        val id = resources.getIdentifier("notice", "drawable", packageName)
        if (id != 0) id else android.R.drawable.ic_media_play
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        running = this
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(
            NotificationChannel(MUSIC_CH, "Music on omace", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Playback controls while music plays on omace"
                setShowBadge(false)
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            }
        )
        startConnectionLoop()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            "TOGGLE" -> sendCmd("TOGGLE")
            "NEXT" -> sendCmd("NEXT")
            "PREV" -> sendCmd("PREV")
            "STOP" -> {
                sendCmd("STOP")
                releaseSessionAndStop()
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        alive = false
        running = null
        isActivePlayback = false
        main.removeCallbacks(idleStop)
        runCatching { socket?.close() }
        runCatching { session?.isActive = false; session?.release() }
        super.onDestroy()
    }

    private fun readHost(): String = readHostFrom(this)

    fun sendCmd(cmd: String) {
        thread(name = "music-cmd") {
            runCatching { socket?.getOutputStream()?.write("$cmd\n".toByteArray()) }
        }
    }

    private fun startConnectionLoop() {
        thread(name = "music-session") {
            var backoff = 1000L
            while (alive) {
                val host = readHost()
                if (host.isEmpty()) {
                    Thread.sleep(5000)
                    continue
                }
                try {
                    Socket().use { s ->
                        socket = s
                        s.tcpNoDelay = true
                        s.soTimeout = 45_000
                        s.connect(InetSocketAddress(host, MUSIC_PORT), 6000)
                        backoff = 1000L
                        s.getOutputStream().write("M_SUB\n".toByteArray())
                        val reader = s.getInputStream().bufferedReader()
                        while (alive) {
                            val line = reader.readLine() ?: break
                            if (line.startsWith("P ")) {
                                val obj = runCatching { JSONObject(line.drop(2)) }.getOrNull() ?: continue
                                main.post { onState(host, obj) }
                            }
                        }
                    }
                } catch (_: Exception) {
                } finally {
                    socket = null
                }
                if (alive) {
                    Thread.sleep(backoff)
                    backoff = (backoff * 2).coerceAtMost(30_000L)
                }
            }
        }
    }

    private fun ensureSession() {
        if (session != null) return
        val ms = MediaSession(this, "apportd-music")
        ms.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = sendCmd("RESUME")
            override fun onPause() = sendCmd("PAUSE")
            override fun onSkipToNext() = sendCmd("NEXT")
            override fun onSkipToPrevious() = sendCmd("PREV")
            override fun onSeekTo(pos: Long) = sendCmd("SEEK $pos")
            override fun onStop() {
                sendCmd("STOP")
                releaseSessionAndStop()
            }
        })
        val vp = object : VolumeProvider(VOLUME_CONTROL_ABSOLUTE, 90, currentVol) {
            override fun onAdjustVolume(direction: Int) {
                val delta = when (direction) {
                    AudioManager.ADJUST_RAISE -> 5
                    AudioManager.ADJUST_LOWER -> -5
                    else -> return
                }
                val next = (currentVolume + delta).coerceIn(0, 90)
                currentVolume = next
                currentVol = next
                sendCmd("VOL $next")
            }

            override fun onSetVolumeTo(volume: Int) {
                val next = volume.coerceIn(0, 90)
                currentVolume = next
                currentVol = next
                sendCmd("VOL $next")
            }
        }
        ms.setPlaybackToRemote(vp)
        ms.isActive = true
        session = ms
        volumeProvider = vp
    }

    private fun onState(host: String, st: JSONObject) {
        lastState = st
        val stopped = st.optBoolean("stopped", true)
        val id = st.optString("id")
        val playing = st.optBoolean("playing", false)
        if (stopped || id.isEmpty()) {
            isActivePlayback = false
            releaseSession()
            return
        }
        isActivePlayback = true
        ensureSession()
        val vol = st.optInt("vol", currentVol).coerceIn(0, 90)
        if (vol != currentVol) {
            currentVol = vol
            volumeProvider?.currentVolume = vol
        }

        main.removeCallbacks(idleStop)
        if (!playing) {
            main.postDelayed(idleStop, 10 * 60_000L)
        }

        val artUrl = st.optString("art")
        if (artUrl.isNotEmpty() && artUrl != lastArtUrl) {
            lastArtUrl = artUrl
            fetchArtAsync(host, artUrl)
        }
        updateMedia(st)
    }

    private fun fetchArtAsync(host: String, url: String) {
        thread(name = "music-art") {
            val bmp = runCatching {
                val enc = URLEncoder.encode(url, "UTF-8")
                val conn = java.net.URL("http://$host:$MUSIC_PORT/art?u=$enc&s=240").openConnection() as HttpURLConnection
                conn.connectTimeout = 4000
                conn.readTimeout = 4000
                try {
                    if (conn.responseCode == 200) BitmapFactory.decodeStream(conn.inputStream) else null
                } finally {
                    conn.disconnect()
                }
            }.getOrNull()
            if (bmp != null) {
                main.post {
                    if (lastArtUrl == url) {
                        lastArtBmp = bmp
                        lastState?.let { updateMedia(it) }
                    }
                }
            }
        }
    }

    private fun updateMedia(st: JSONObject) {
        val ms = session ?: return
        val title = st.optString("title").ifEmpty { st.optString("id") }
        val artist = st.optString("artist")
        val album = st.optString("album")
        val playing = st.optBoolean("playing", false)
        val pos = st.optLong("pos", 0L).coerceAtLeast(0L)
        val dur = st.optLong("dur", 0L).coerceAtLeast(0L)

        val meta = MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
            .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, dur)
            .apply { lastArtBmp?.let { putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) } }
            .build()
        ms.setMetadata(meta)

        val actions = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
            PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or
            PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_SEEK_TO or
            PlaybackState.ACTION_STOP
        val pb = PlaybackState.Builder()
            .setActions(actions)
            .setState(
                if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                pos,
                if (playing) 1f else 0f
            )
            .build()
        ms.setPlaybackState(pb)

        val open = PendingIntent.getActivity(
            this, 10,
            Intent(Intent.ACTION_VIEW).setClassName(this, "dev.acephos.apportd.ApportdActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).setData(Uri.parse("apportd:music")),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        fun actionIntent(req: Int, act: String) = PendingIntent.getBroadcast(
            this, req, Intent(this, MusicAction::class.java).setAction(act),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )

        val prevAct = Notification.Action.Builder(android.R.drawable.ic_media_previous, "Previous", actionIntent(11, "PREV")).build()
        val toggleAct = Notification.Action.Builder(
            if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play,
            if (playing) "Pause" else "Play",
            actionIntent(12, "TOGGLE")
        ).build()
        val nextAct = Notification.Action.Builder(android.R.drawable.ic_media_next, "Next", actionIntent(13, "NEXT")).build()

        val notif = Notification.Builder(this, MUSIC_CH)
            .setSmallIcon(smallIcon)
            .setContentTitle(title)
            .setContentText(if (artist.isEmpty()) "Playing on omace" else "$artist · omace")
            .apply { lastArtBmp?.let { setLargeIcon(it) } }
            .setContentIntent(open)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOngoing(playing)
            .addAction(prevAct)
            .addAction(toggleAct)
            .addAction(nextAct)
            .setStyle(Notification.MediaStyle().setMediaSession(ms.sessionToken).setShowActionsInCompactView(0, 1, 2))
            .build()

        if (playing) {
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(MUSIC_NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
            } else {
                startForeground(MUSIC_NOTIF_ID, notif)
            }
            inForeground = true
        } else {
            if (inForeground) {
                stopForeground(STOP_FOREGROUND_DETACH)
                inForeground = false
            }
            getSystemService(NotificationManager::class.java).notify(MUSIC_NOTIF_ID, notif)
        }
    }

    private fun releaseSession() {
        main.removeCallbacks(idleStop)
        runCatching { session?.isActive = false; session?.release() }
        session = null
        volumeProvider = null
        if (inForeground) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            inForeground = false
        }
        getSystemService(NotificationManager::class.java).cancel(MUSIC_NOTIF_ID)
    }

    private fun releaseSessionAndStop() {
        releaseSession()
        stopSelf()
    }

    companion object {
        @Volatile private var running: MusicSession? = null

        private fun readHostFrom(context: Context): String {
            val raw = runCatching { File(context.filesDir, "data/apportd/address").readText().trim() }.getOrDefault("")
            return if (raw.count { it == ':' } == 1) raw.substringBefore(':') else raw
        }

        private fun readVolTarget(context: Context): String =
            runCatching { File(context.filesDir, "data/apportd/vol_target").readText().trim() }.getOrDefault("")

        fun wantsHardwareVolume(context: Context): Boolean {
            val target = readVolTarget(context)
            if (target == "music" || target == "yt") return true
            return running?.isActivePlayback == true
        }

        fun handleHardwareVolume(context: Context, delta: Int): Boolean {
            val target = readVolTarget(context)
            if (target == "yt") {
                val host = readHostFrom(context)
                if (host.isEmpty()) return false
                thread(name = "yt-vol") {
                    runCatching {
                        Socket().use { s ->
                            s.tcpNoDelay = true
                            s.connect(InetSocketAddress(host, YT_PORT), 2000)
                            s.getOutputStream().write("VOL_DELTA $delta\n".toByteArray())
                        }
                    }
                }
                return true
            }
            val r = running
            if (target == "music" || r?.isActivePlayback == true) {
                if (r != null && r.socket != null) {
                    r.sendCmd("VOL_DELTA $delta")
                } else {
                    val host = readHostFrom(context)
                    if (host.isEmpty()) return false
                    thread(name = "music-vol") {
                        runCatching {
                            Socket().use { s ->
                                s.tcpNoDelay = true
                                s.connect(InetSocketAddress(host, MUSIC_PORT), 2000)
                                s.getOutputStream().write("VOL_DELTA $delta\n".toByteArray())
                            }
                        }
                    }
                }
                return true
            }
            return false
        }

        fun ensure(context: Context) {
            if (running != null) return
            if (readHostFrom(context).isEmpty()) return
            runCatching { context.startService(Intent(context, MusicSession::class.java)) }
        }
    }
}

class MusicAction : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val act = intent.action ?: return
        runCatching { context.startService(Intent(context, MusicSession::class.java).setAction(act)) }
    }
}
