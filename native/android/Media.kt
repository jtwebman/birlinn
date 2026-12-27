package dev.birlinn.host

import android.annotation.TargetApi
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock

object BirlinnMedia {
    @JvmStatic external fun bind()
    @JvmStatic external fun focusChanged(change: Int)
    @JvmStatic external fun noisy()
    @JvmStatic external fun command(command: Int, positionMs: Long)

    private const val NOTIFICATION = 0x6d656469
    private const val CHANNEL = "birlinn.media"

    // Android takes the notification down this long after it was last posted, so it goes even when
    // the process died and could not. While playing it is posted again halfway; paused, it goes
    // when the system's own media controls time out, after ten minutes.
    private const val PLAYING_MS = 60_000L
    private const val PAUSED_MS = 600_000L

    private lateinit var app: Context
    private val main = Handler(Looper.getMainLooper())
    private val POST = Any()
    private var focused = false
    // An AudioFocusRequest, a class that Android 8 brought.
    private var request: Any? = null
    private var session: MediaSession? = null
    private var shown: List<Any?>? = null
    private var cover: android.graphics.Bitmap? = null
    private val hosts = mutableSetOf<Activity>()

    private val becameNoisy = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) noisy()
        }
    }

    fun init(activity: Activity) {
        app = activity.applicationContext
        // Controls left by a process that died, or by an app that ended and is opened again.
        if (session == null || (hosts.isNotEmpty() && hosts.all { it.isFinishing })) hide()
        hosts += activity
        bind()
    }

    // Rune ends the app with its last activity, unless that is only recreated for a configuration
    // change, so nothing would take the controls down later.
    fun gone(activity: Activity) {
        hosts -= activity
        if (hosts.isEmpty() && !activity.isChangingConfigurations) hide()
    }

    private fun audio() = app.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private fun notifications() = app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    // audio_session's music configuration: AUDIOFOCUS_GAIN for media, and the system ducks us
    // itself on a duckable loss (setWillPauseWhenDucked false), so no callback comes for one.
    @JvmStatic @Synchronized fun focus(wanted: Boolean): Boolean {
        if (!wanted) {
            if (focused) {
                if (Build.VERSION.SDK_INT >= 26) abandon() else abandonBefore8()
                focused = false
                app.unregisterReceiver(becameNoisy)
            }
            return true
        }
        val answer = if (Build.VERSION.SDK_INT >= 26) ask() else askBefore8()
        val granted = answer == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        if (granted && !focused) {
            focused = true
            val noise = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            if (Build.VERSION.SDK_INT >= 33) {
                app.registerReceiver(becameNoisy, noise, Context.RECEIVER_NOT_EXPORTED)
            } else {
                // Only the system may send this one.
                app.registerReceiver(becameNoisy, noise)
            }
        }
        return granted
    }

    private fun changed(change: Int) {
        if (change == AudioManager.AUDIOFOCUS_LOSS) focus(false)
        focusChanged(change)
    }

    @TargetApi(26)
    private fun ask(): Int {
        val wanted = request as AudioFocusRequest? ?: AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build()
            )
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener({ changed(it) }, main)
            .build()
        val answer = audio().requestAudioFocus(wanted)
        if (answer == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) request = wanted
        return answer
    }

    @TargetApi(26)
    private fun abandon() {
        (request as AudioFocusRequest?)?.let { audio().abandonAudioFocusRequest(it) }
        request = null
    }

    // Before Android 8 the system doesn't duck us itself: a duckable loss comes as a change.
    private val listener = AudioManager.OnAudioFocusChangeListener { change -> main.post { changed(change) } }

    @Suppress("DEPRECATION")
    private fun askBefore8(): Int =
        audio().requestAudioFocus(listener, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN)

    @Suppress("DEPRECATION")
    private fun abandonBefore8() {
        audio().abandonAudioFocus(listener)
    }

    @JvmStatic fun nowPlaying(
        title: String?, artist: String, art: ByteArray?, lengthMs: Long,
        playing: Boolean, positionMs: Long, channel: String,
    ) {
        main.post { show(title, artist, art, lengthMs, playing, positionMs, channel) }
    }

    private fun show(
        title: String?, artist: String, art: ByteArray?, lengthMs: Long,
        playing: Boolean, positionMs: Long, channel: String,
    ) {
        if (title == null || hosts.isEmpty()) return hide()
        val media = session ?: MediaSession(app, "birlinn").also {
            it.setCallback(callback, main)
            it.isActive = true
            session = it
        }
        val metadata = listOf(title, artist, art?.contentHashCode(), lengthMs)
        if (metadata != shown) {
            shown = metadata
            cover = art?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
            media.setMetadata(
                MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                    .apply { cover?.let { putBitmap(MediaMetadata.METADATA_KEY_ART, it) } }
                    .apply { if (lengthMs >= 0) putLong(MediaMetadata.METADATA_KEY_DURATION, lengthMs) }
                    .build()
            )
        }
        val seek = if (lengthMs >= 0) PlaybackState.ACTION_SEEK_TO else 0L
        media.setPlaybackState(
            PlaybackState.Builder()
                .setActions(
                    PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
                        PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP or
                        PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or seek
                )
                .setState(
                    if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                    positionMs, if (playing) 1f else 0f,
                )
                .build()
        )
        notify(media, title, artist, cover, channel, playing)
    }

    private fun hide() {
        main.removeCallbacksAndMessages(POST)
        session?.release()
        session = null
        shown = null
        cover = null
        notifications().cancel(NOTIFICATION)
    }

    private fun post(notification: Notification, playing: Boolean) {
        main.removeCallbacksAndMessages(POST)
        notifications().notify(NOTIFICATION, notification)
        // Handler.postDelayed with a token needs Android 9.
        if (playing) {
            main.postAtTime({ post(notification, true) }, POST, SystemClock.uptimeMillis() + PLAYING_MS / 2)
        } else if (Build.VERSION.SDK_INT < 26) {
            // No setTimeoutAfter there. Controls of a process that died stay until the app opens again.
            main.postAtTime({ hide() }, POST, SystemClock.uptimeMillis() + PAUSED_MS)
        }
    }

    // The app's white silhouette when it gives one (`notification_icon` in `[android]`), as the
    // status bar tints it; the launcher icon otherwise.
    @android.annotation.SuppressLint("DiscouragedApi")
    private fun smallIcon(): Int =
        app.resources.getIdentifier("birlinn_notification", "drawable", app.packageName)
            .takeIf { it != 0 } ?: app.applicationInfo.icon

    // Android 13 and later draw the controls from the session's state and post a media
    // session's notification without POST_NOTIFICATIONS.
    private fun notify(media: MediaSession, title: String, artist: String, art: android.graphics.Bitmap?, channel: String, playing: Boolean) {
        val open = app.packageManager.getLaunchIntentForPackage(app.packageName)?.let {
            PendingIntent.getActivity(app, 0, it, PendingIntent.FLAG_IMMUTABLE)
        }
        post(
            builder(channel, if (playing) PLAYING_MS else PAUSED_MS)
                .setSmallIcon(smallIcon())
                .setContentTitle(title)
                .setContentText(artist)
                .setLargeIcon(art)
                .setContentIntent(open)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setStyle(Notification.MediaStyle().setMediaSession(media.sessionToken))
                .build(),
            playing,
        )
    }

    // Channels and timeouts came with Android 8.
    @Suppress("DEPRECATION")
    private fun builder(channel: String, timeoutMs: Long): Notification.Builder {
        if (Build.VERSION.SDK_INT < 26) return Notification.Builder(app)
        notifications().createNotificationChannel(NotificationChannel(CHANNEL, channel, NotificationManager.IMPORTANCE_LOW))
        return Notification.Builder(app, CHANNEL).setTimeoutAfter(timeoutMs)
    }

    private val callback = object : MediaSession.Callback() {
        override fun onPlay() = command(1, 0)
        override fun onPause() = command(2, 0)
        override fun onSkipToNext() = command(3, 0)
        override fun onSkipToPrevious() = command(4, 0)
        override fun onSeekTo(position: Long) = command(5, position)
        override fun onStop() = command(6, 0)
    }
}
