package ronin.phone

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.speech.RecognizerIntent
import android.text.InputType
import android.view.View
import android.view.WindowInsets
import android.webkit.JavascriptInterface
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONObject
import kotlin.concurrent.thread

/** One window: connecting to the Mac, or the page the Mac shows. The page is the same one every phone gets; the app adds voice, notifications and a safer place for the key. */
class Main : Activity() {
    companion object { @Volatile var front = false }
    private val main = Handler(Looper.getMainLooper())
    private lateinit var root: FrameLayout
    private var web: WebView? = null
    private var mac: Mac? = null
    private var turn = 0   // the newest attempt counts, older ones are ignored

    override fun onCreate(s: Bundle?) {
        super.onCreate(s); root = FrameLayout(this)
        root.setOnApplyWindowInsetsListener { v, i ->
            if (Build.VERSION.SDK_INT >= 30) { val b = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime()); v.setPadding(b.left, b.top, b.right, b.bottom); WindowInsets.CONSUMED }
            else { @Suppress("DEPRECATION") v.setPadding(i.systemWindowInsetLeft, i.systemWindowInsetTop, i.systemWindowInsetRight, i.systemWindowInsetBottom); @Suppress("DEPRECATION") i.consumeSystemWindowInsets() }
        }
        setContentView(root); if (!link(intent)) begin()
    }
    override fun onNewIntent(i: Intent) { super.onNewIntent(i); link(i) }
    override fun onStart() { super.onStart(); front = true; Watch.seen(this) }
    override fun onStop() { front = false; Watch.left(); super.onStop() }
    override fun onRequestPermissionsResult(q: Int, p: Array<out String>, r: IntArray) { super.onRequestPermissionsResult(q, p, r); if (front) Watch.again(this) }   // now the notice that he is working can show
    override fun onDestroy() { turn++; web?.destroy(); super.onDestroy() }

    /** "Open in the Ronin app": fills in the address and the code. */
    private fun link(i: Intent?): Boolean {
        val u = i?.data?.takeIf { it.scheme == "ronin" && it.host == "pair" } ?: return false; i.data = null
        setup(u.getQueryParameter("a") ?: "", u.getQueryParameter("c") ?: "", ""); return true
    }
    private fun begin() { mac = Link.mine(this); mac?.let { reach(it) } ?: setup("", "", "") }

    // MARK: reaching the Mac
    private fun reach(m: Mac, quiet: Boolean = false) {
        val my = ++turn; if (!quiet) message("Looking for ${m.name}…", "", null)
        thread {
            val r = runCatching { Link.real(m) }
            main.post {
                if (my != turn || isDestroyed) return@post
                val no = r.exceptionOrNull()
                when {
                    r.getOrNull() == true -> page(m)
                    r.getOrNull() == false -> message("This isn't your Mac", "Something else answers at ${m.at}, and it can't prove that it is ${m.name}. Your key was not sent. Connect again from the Mac's Settings, Phone.", "Connect again") { setup("", "", "") }
                    no is Link.Refused && no.code == 404 -> { Link.forget(this); setup(m.at, "", "${m.name} doesn't know this phone any more. Connect it again.") }
                    else -> { message("I can't reach ${m.name}", "Is it awake, with Ronin open? Is Tailscale switched on here and there? I keep trying.", "Connect to another Mac") { setup("", "", "") }; main.postDelayed({ if (my == turn) reach(m, true) }, 4000) }
                }
            }
        }
    }
    @SuppressLint("SetJavaScriptEnabled")
    private fun page(m: Mac) {
        mac = m; val home = "http://${m.at}/"; web?.destroy()
        val w = WebView(this).apply {
            setBackgroundColor(getColor(R.color.back)); settings.javaScriptEnabled = true; settings.allowFileAccess = false; settings.allowContentAccess = false; settings.setGeolocationEnabled(false)
            webViewClient = object : WebViewClient() {
                // Links in an answer open in the browser. In here there is only the Mac's own page.
                override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest): Boolean {
                    if (r.url.toString() == home) return false
                    if (r.url.scheme in listOf("http", "https") && r.hasGesture()) try { startActivity(Intent(Intent.ACTION_VIEW, r.url)) } catch (_: ActivityNotFoundException) {}
                    return true
                }
                override fun shouldInterceptRequest(v: WebView, r: WebResourceRequest): WebResourceResponse? =
                    if (r.url.scheme == "http" && r.url.encodedAuthority == m.at) null else WebResourceResponse("text/plain", "utf-8", 403, "No", emptyMap(), "".byteInputStream())
                override fun onReceivedError(v: WebView, r: WebResourceRequest, e: WebResourceError) { if (r.isForMainFrame) reach(m) }
            }
            addJavascriptInterface(Bridge(m), "RoninApp"); loadUrl(home)
        }
        web = w; root.removeAllViews(); root.addView(w)
    }
    /** What the page may ask of the app. */
    inner class Bridge(private val m: Mac) {
        @JavascriptInterface fun key() = m.key
        @JavascriptInterface fun canHear() = ask().resolveActivity(packageManager) != null
        @JavascriptInterface fun hear() { main.post { try { @Suppress("DEPRECATION") startActivityForResult(ask(), 1) } catch (_: ActivityNotFoundException) {} } }
        /** A job was given: follow it, also when the app is closed. */
        @JavascriptInterface fun sent() { main.post {
            if (Build.VERSION.SDK_INT >= 33 && !getPreferences(MODE_PRIVATE).getBoolean("asked", false)) { getPreferences(MODE_PRIVATE).edit().putBoolean("asked", true).apply(); requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 2) }
            if (front) Watch.start(this@Main)
        } }
        @JavascriptInterface fun lost() { main.post { Link.forget(this@Main); setup(m.at, "", "${m.name} doesn't know this phone any more. Connect it again.") } }
        private fun ask() = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM).putExtra(RecognizerIntent.EXTRA_PROMPT, "What should Ronin do?")
    }
    @Deprecated("Deprecated in Java") override fun onActivityResult(q: Int, r: Int, d: Intent?) {
        val t = d?.takeIf { q == 1 && r == RESULT_OK }?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull() ?: return
        web?.evaluateJavascript("roninHeard(${JSONObject.quote(t)})", null)
    }

    // MARK: the app's own two screens
    private val unit get() = resources.displayMetrics.density
    private fun column(): LinearLayout {
        web?.destroy(); web = null; root.removeAllViews()
        val c = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; val p = (24 * unit).toInt(); setPadding(p, (40 * unit).toInt(), p, p) }
        root.addView(ScrollView(this).apply { setBackgroundColor(getColor(R.color.back)); isFillViewport = true; addView(c) }); return c
    }
    private fun LinearLayout.words(t: String, size: Float, color: Int = R.color.text) = TextView(context).also { it.text = t; it.textSize = size; it.setTextColor(getColor(color)); it.setPadding(0, 0, 0, (14 * unit).toInt()); addView(it) }
    private fun LinearLayout.field(label: String, value: String, hint: String, kind: Int): EditText {
        val l = words(label, 15f).apply { setPadding(0, (8 * unit).toInt(), 0, 0) }
        return EditText(context).also { it.id = View.generateViewId(); l.labelFor = it.id; it.setText(value); it.hint = hint; it.inputType = kind; it.setTextColor(getColor(R.color.text)); it.setHintTextColor(getColor(R.color.soft)); it.minHeight = (52 * unit).toInt(); addView(it) }
    }
    private fun LinearLayout.press(t: String, go: (Button) -> Unit) = Button(context).also { it.text = t; it.isAllCaps = false; it.textSize = 16f; it.setTextColor(getColor(R.color.onRed)); it.backgroundTintList = getColorStateList(R.color.red); it.minHeight = (54 * unit).toInt(); it.setOnClickListener { _ -> go(it) }; addView(it, LinearLayout.LayoutParams(-1, -2).apply { topMargin = (18 * unit).toInt() }) }
    private fun message(title: String, text: String, button: String?, go: () -> Unit = {}) = column().run { words(title, 24f); if (text.isNotEmpty()) words(text, 16f, R.color.soft); if (button != null) press(button) { go() } }

    private fun setup(at: String, code: String, why: String) {
        turn++; column().apply {
            words("Connect to your Mac", 24f)
            words(if (code.isEmpty()) "On the Mac, open Ronin's Settings, Phone, and press “Connect a phone”. Point this phone's camera at the picture there, or type what stands next to it." else "Press Connect if this is the address your Mac shows.", 16f, R.color.soft)
            val a = field("Address", at, "100.x.y.z:47610", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI)
            val c = field("Code", code, "XXXX-XXXX-XXXX", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS)
            val no = words(why, 15f, R.color.red).apply { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE; setPadding(0, (10 * unit).toInt(), 0, 0) }
            press("Connect") { b ->
                val to = a.text.toString().trim().removePrefix("http://").trimEnd('/'); if (!Link.allowed(to)) { no.text = "That isn't a Tailscale address. It starts with 100 and ends with a colon and a number."; return@press }
                b.isEnabled = false; no.text = ""; val my = ++turn
                val name = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL
                thread { val r = runCatching { Link.pair(to, c.text.toString(), name).also { Link.keep(this@Main, it) } }
                    main.post { if (my != turn || isDestroyed) return@post; b.isEnabled = true
                        r.fold({ page(it) }, { no.text = if (it is Link.Refused) it.message else "I can't reach the Mac. Is Tailscale switched on, here and there?" }) } }
            }
        }
    }
}
