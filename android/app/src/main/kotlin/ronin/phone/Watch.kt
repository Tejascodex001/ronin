package ronin.phone

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.Build
import android.os.IBinder
import org.json.JSONObject
import java.util.UUID
import kotlin.concurrent.thread

/** Follows the job you just gave, also when the app is closed: shows where it stands, brings his questions, and says when it is done. Then it ends itself. */
class Watch : Service() {
    companion object {
        private const val LIVE = 1; private const val ASK = 2; private const val DONE = 3
        fun start(c: Context) { c.startForegroundService(Intent(c, Watch::class.java)) }
        @Volatile private var live: Watch? = null
        /** You left the app in the middle of a job: a question that was on its screen now comes as a notification. */
        fun left() { live?.let { w -> thread { synchronized(w) { w.asked = ""; w.last?.let(w::look) } } } }
        fun again(c: Context) { if (live != null) start(c) }
        /** The app itself shows everything, so while it is in front no notification is needed. */
        fun seen(c: Context) { c.getSystemService(NotificationManager::class.java).apply { cancel(ASK); cancel(DONE) } }
    }
    private val notes by lazy { getSystemService(NotificationManager::class.java) }
    @Volatile private var runner: Thread? = null
    @Volatile private var ended = false
    private var asked = ""; private var step = ""; private var last: JSONObject? = null
    override fun onBind(i: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate(); live = this
        notes.createNotificationChannel(NotificationChannel("live", "Jobs at work", NotificationManager.IMPORTANCE_LOW))
        notes.createNotificationChannel(NotificationChannel("ask", "Questions and answers", NotificationManager.IMPORTANCE_HIGH))
    }
    override fun onStartCommand(i: Intent?, flags: Int, id: Int): Int {
        val n = live("Starting…"); if (Build.VERSION.SDK_INT >= 34) startForeground(LIVE, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE) else startForeground(LIVE, n)
        val m = Link.mine(this) ?: return stop()
        i?.action?.let { a -> val about = i.getStringExtra("about") ?: ""; notes.cancel(ASK); thread { tell(m, a, about) } }
        if (runner?.isAlive != true) { ended = false; runner = thread { follow(m) } }
        return START_NOT_STICKY
    }
    override fun onDestroy() { ended = true; live = null; runner?.interrupt(); super.onDestroy() }
    private fun stop(): Int { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf(); return START_NOT_STICKY }

    private fun tell(m: Mac, what: String, about: String) {
        val j = JSONObject().put("key", UUID.randomUUID().toString()).put("do", what).put("about", about)
        for (k in 1..3) try { Link.post(m.at, "/do", j, m.key); return }
        catch (e: Link.Refused) { return say(DONE, "Ronin", e.message ?: "") }
        catch (e: Exception) { if (k == 3) return say(DONE, "Your answer didn't reach the Mac", "Open Ronin to try again."); Thread.sleep(1000L * k) }
    }
    private fun follow(m: Mac) {
        var lost = 0L
        while (!ended) {
            try {
                if (!Link.real(m)) break
                Link.follow(m) { s -> lost = 0; synchronized(this) { last = s; look(s) }; !ended && s.optBoolean("busy") }
                break   // the job is over
            } catch (e: Link.Refused) { if (e.code in listOf(401, 404)) break } catch (_: InterruptedException) { break } catch (_: Exception) {}
            // A tunnel, a lift, a sleeping Mac: try for ten minutes.
            val now = System.currentTimeMillis(); if (lost == 0L) lost = now
            if (now - lost > 600_000) { if (!Main.front) say(DONE, "I lost ${m.name}", "The job may still be going on there. Open Ronin to look."); break }
            try { Thread.sleep(4000) } catch (_: InterruptedException) { break }
        }
        if (!ended) { notes.cancel(ASK); stop() }
    }
    private fun look(s: JSONObject) {
        val now = s.getJSONObject("now"); val ask = s.optJSONObject("ask"); val pick = s.optJSONObject("choice")
        if (s.optBoolean("busy")) {
            val l = now.getJSONArray("steps"); val t = if (ask != null || pick != null) "Waiting for you" else if (l.length() > 0) l.getString(l.length() - 1) else "Thinking…"
            if (t != step) { step = t; notes.notify(LIVE, live(t)) }
        } else if (!Main.front) say(DONE, now.optString("you").take(80).ifEmpty { "Done" }, now.optString("reply").replace("**", "").replace("`", "").trim().take(600).ifEmpty { "Done." })
        val q = ask ?: pick
        if (q == null) { if (asked.isNotEmpty()) notes.cancel(ASK); asked = "" }
        else if (q.getString("id") != asked) { asked = q.getString("id"); if (!Main.front) question(q, ask != null) }
    }

    // MARK: notifications
    private fun open(): PendingIntent = PendingIntent.getActivity(this, 0, Intent(this, Main::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE)
    private fun base(channel: String) = Notification.Builder(this, channel).setSmallIcon(R.drawable.mark).setColor(0xFFC8301F.toInt()).setContentIntent(open())
    private fun live(t: String): Notification = base("live").setContentTitle("Ronin is working on your Mac").setContentText(t).setOngoing(true).setOnlyAlertOnce(true).addAction(button("Stop", "stop", "", false)).build()
    private fun say(id: Int, title: String, text: String) = notes.notify(id, base("ask").setContentTitle(title).setContentText(text).setStyle(Notification.BigTextStyle().bigText(text)).setAutoCancel(true).setVisibility(Notification.VISIBILITY_PRIVATE).build())
    private fun question(q: JSONObject, yesNo: Boolean) {
        val id = q.getString("id"); val b = base("ask").setContentTitle(q.getString("title")).setStyle(Notification.BigTextStyle().bigText(q.optString("detail").take(900))).setContentText(q.optString("detail").take(200)).setAutoCancel(true).setVisibility(Notification.VISIBILITY_PRIVATE)
        if (yesNo) b.addAction(button("Yes", "yes", id, true)).addAction(button("No", "no", id, false)) else b.setContentText("Tap to choose")
        notes.notify(ASK, b.build())
    }
    /** "Yes" needs the phone unlocked: whoever picks it up from the table can't say it for you. */
    private fun button(t: String, what: String, about: String, unlock: Boolean): Notification.Action {
        val i = Intent(this, Watch::class.java).setAction(what).putExtra("about", about)
        val p = PendingIntent.getForegroundService(this, (what + about).hashCode(), i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        return Notification.Action.Builder(null as Icon?, t, p).apply { if (unlock && Build.VERSION.SDK_INT >= 31) setAuthenticationRequired(true) }.build()
    }
}
