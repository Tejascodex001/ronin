import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.UiAutomation;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Rect;
import android.graphics.RectF;
import android.os.*;
import android.util.Base64;
import android.view.*;
import android.view.accessibility.*;
import java.io.*;
import java.util.*;
import org.json.*;

/**
 * Ronin's eyes and hands on an Android emulator: one small program that stays on for a test and answers in milliseconds, where `uiautomator dump` starts afresh and
 * waits a full second each time. It is started with app_process as the shell user, so nothing is installed. It deletes its own file, and ends when Ronin lets go of it.
 * One line in (words between tabs, texts in base64), one line of JSON out. Phone.swift holds it in built form; build.py makes it, and run.py checks that the two match.
 */
public class Reader {
    static UiAutomation ui; static long until; static volatile long last = SystemClock.uptimeMillis(); static final List<String> toasts = new ArrayList<>(); static List<AccessibilityNodeInfo> seen = new ArrayList<>();

    public static void main(String[] a) throws Exception {
        PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), true, "UTF-8"); System.setOut(System.err);
        new File(System.getenv("CLASSPATH")).delete(); Looper.prepareMainLooper();
        HandlerThread t = new HandlerThread("ronin"); t.start();
        try {
            Class<?> link = Class.forName("android.app.IUiAutomationConnection"); Object c = Class.forName("android.app.UiAutomationConnection").getConstructor().newInstance();
            ui = UiAutomation.class.getDeclaredConstructor(Looper.class, link).newInstance(t.getLooper(), c);
            UiAutomation.class.getMethod("connect", int.class).invoke(ui, UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES);
            ui.setOnAccessibilityEventListener(e -> {
                if ("com.android.systemui".contentEquals(e.getPackageName() == null ? "" : e.getPackageName())) return; // the clock in the corner is not the app
                if (e.getEventType() == AccessibilityEvent.TYPE_NOTIFICATION_STATE_CHANGED && String.valueOf(e.getClassName()).contains("Toast")) synchronized (toasts) { toasts.add(e.getPackageName() + "\t" + TextUtils(e.getText())); }
                last = SystemClock.uptimeMillis();
            });
            fresh(); out.println("{\"ready\":" + Build.VERSION.SDK_INT + ",\"now\":" + System.currentTimeMillis() / 1000.0 + "}");
        } catch (Throwable e) { while (e.getCause() != null) e = e.getCause(); out.println(new JSONObject().put("error", "" + e)); System.exit(1); }
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, "UTF-8"));
        for (String l; (l = in.readLine()) != null; ) {
            JSONObject r; try { r = answer(l.split("\t", -1)); } catch (Throwable e) { r = new JSONObject().put("error", "" + e); }
            out.println(r);
        }
        System.exit(0);
    }
    static String TextUtils(List<CharSequence> l) { return android.text.TextUtils.join(" ", l); }
    static String text(String b) throws Exception { return new String(Base64.decode(b, 0), "UTF-8"); }
    static int n(String s) { return Integer.parseInt(s); }
    /** Says again what we want to hear, which also makes Android forget what it remembered of the last screen. */
    static void fresh() { AccessibilityServiceInfo i = ui.getServiceInfo(); i.eventTypes = AccessibilityEvent.TYPES_ALL_MASK; i.notificationTimeout = 0; i.flags |= AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS | AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS; ui.setServiceInfo(i); }

    static JSONObject answer(String[] a) throws Exception {
        JSONObject r = new JSONObject(); long t0 = SystemClock.uptimeMillis();
        switch (a[0]) {
            case "tree": tree(r, a[1].equals("1")); break;
            case "quiet": { long gap = n(a[1]), most = n(a[2]); while (true) { long now = SystemClock.uptimeMillis(); if (now - t0 >= most || now - Math.max(last, t0 - gap + n(a[3])) >= gap) break; Thread.sleep(15); } break; }
            case "tap": { float x = n(a[1]), y = n(a[2]); r.put("ok", touch(0, x, y, t0, t0)); Thread.sleep(n(a[3])); r.put("up", touch(1, x, y, t0, SystemClock.uptimeMillis())); break; }
            case "swipe": { float x = n(a[1]), y = n(a[2]), p = n(a[3]), q = n(a[4]); int steps = n(a[5]) / 10; touch(0, x, y, t0, t0);
                for (int i = 1; i <= steps; i++) { Thread.sleep(8); float k = (float) i / steps; touch(2, x + (p - x) * k, y + (q - y) * k, t0, SystemClock.uptimeMillis()); }
                Thread.sleep(120); touch(2, p, q, t0, SystemClock.uptimeMillis()); touch(1, p, q, t0, SystemClock.uptimeMillis()); break; } // held still at the end, so that it does not fly on
            case "key": key(n(a[1]), n(a[2])); break;
            case "chars": { KeyEvent[] l = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD).getEvents(text(a[1]).toCharArray()); r.put("ok", l != null); if (l != null) for (int k = 0; k < l.length; k++) ui.injectInputEvent(l[k], k % 20 == 19 || k == l.length - 1); break; } // waiting for each one would take a tenth of a second a letter
            case "act": { AccessibilityNodeInfo i = seen.get(n(a[1])); Bundle b = new Bundle(); if (a.length > 3) b.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text(a[3])); r.put("ok", i.performAction(n(a[2]), b)); break; }
            case "rotate": r.put("ok", ui.setRotation(n(a[1]))); break;
            case "look": look(r); break;
            case "shot": { Bitmap b = ui.takeScreenshot(); if (b == null) break; float k = Math.min(1f, 1100f / Math.max(b.getWidth(), b.getHeight())); ByteArrayOutputStream o = new ByteArrayOutputStream();
                Bitmap.createScaledBitmap(b.copy(Bitmap.Config.ARGB_8888, false), (int) (b.getWidth() * k), (int) (b.getHeight() * k), true).compress(Bitmap.CompressFormat.JPEG, 75, o); r.put("jpeg", Base64.encodeToString(o.toByteArray(), Base64.NO_WRAP)); break; }
            case "apps": apps(r); break;
            default: r.put("error", "unknown");
        }
        return r.put("ms", SystemClock.uptimeMillis() - t0);
    }
    static boolean touch(int what, float x, float y, long down, long now) { MotionEvent e = MotionEvent.obtain(down, now, what, x, y, 0); e.setSource(InputDevice.SOURCE_TOUCHSCREEN); return ui.injectInputEvent(e, what != 2); }
    static void key(int code, int meta) { long t = SystemClock.uptimeMillis(); for (int up = 0; up < 2; up++) ui.injectInputEvent(new KeyEvent(t, SystemClock.uptimeMillis(), up, code, 0, meta, KeyCharacterMap.VIRTUAL_KEYBOARD, 0, 0, InputDevice.SOURCE_KEYBOARD), true); }

    static void tree(JSONObject r, boolean cut) throws Exception {
        fresh(); List<AccessibilityNodeInfo> l = new ArrayList<>(); JSONArray ws = new JSONArray(); final boolean[] done = {false}; until = SystemClock.uptimeMillis() + 7000;
        // An app that is stuck lets us wait. Android only notices when a key is waiting too, so it gets one that does nothing; then Android writes down where the app is stuck.
        Thread nudge = new Thread(() -> { try { Thread.sleep(1500); } catch (InterruptedException e) { return; } if (!done[0]) { long t = SystemClock.uptimeMillis(); for (int up = 0; up < 2; up++) ui.injectInputEvent(new KeyEvent(t, t, up, KeyEvent.KEYCODE_SHIFT_LEFT, 0), false); } }); nudge.start();
        for (AccessibilityWindowInfo w : ui.getWindows()) {
            Rect b = new Rect(); w.getBoundsInScreen(b); AccessibilityNodeInfo root = w.getRoot(); JSONArray nodes = new JSONArray(); int from = l.size(); boolean bar = root != null && "com.android.systemui".contentEquals(String.valueOf(root.getPackageName()));
            if (root != null && w.getType() != AccessibilityWindowInfo.TYPE_INPUT_METHOD && !bar) walk(root, 0, l, nodes, cut);
            ws.put(new JSONObject().put("type", w.getType()).put("layer", w.getLayer()).put("active", w.isActive()).put("title", w.getTitle()).put("pkg", root == null ? null : root.getPackageName()).put("box", box(b)).put("from", from).put("nodes", nodes));
        }
        done[0] = true; nudge.interrupt(); seen = l; r.put("windows", ws); synchronized (toasts) { r.put("toasts", new JSONArray(toasts)); toasts.clear(); }
    }
    static JSONArray box(Rect b) { return new JSONArray().put(b.left).put(b.top).put(b.right).put(b.bottom); }
    static String s(CharSequence c) { if (c == null) return ""; String s = c.toString(); return s.length() > 2000 ? s.substring(0, 2000) : s; }
    static void walk(AccessibilityNodeInfo i, int depth, List<AccessibilityNodeInfo> l, JSONArray out, boolean cut) throws Exception {
        if (l.size() > 1500 || depth > 90 || SystemClock.uptimeMillis() > until) return;
        Rect b = new Rect(); i.getBoundsInScreen(b); l.add(i); StringBuilder f = new StringBuilder(); String hint = s(i.getHintText()), label = "";
        if (i.isClickable()) f.append('c'); if (i.isLongClickable()) f.append('l'); if (i.isEditable()) f.append('e'); if (i.isEnabled()) f.append('n'); if (i.isFocused()) f.append('f'); if (i.isCheckable()) f.append('k'); if (i.isChecked()) f.append('x');
        if (i.isSelected()) f.append('s'); if (i.isScrollable()) f.append('r'); if (i.isPassword()) f.append('p'); if (i.isVisibleToUser()) f.append('v'); if (i.isShowingHintText()) f.append('h'); if (i.isFocusable()) f.append('o'); if (i.getRangeInfo() != null) f.append('g');
        if (i.isEditable() && hint.isEmpty()) { AccessibilityNodeInfo by = i.getLabeledBy(); if (by != null) label = s(by.getText()); }
        String text = s(i.getText());
        out.put(new JSONArray().put(depth).put(s(i.getClassName())).put(text).put(s(i.getContentDescription())).put(hint.isEmpty() ? label : hint).put(s(i.getViewIdResourceName())).put(s(i.getError())).put(Build.VERSION.SDK_INT >= 30 ? s(i.getStateDescription()) : "").put(f.toString()).put(box(b)).put(cut && !text.isEmpty() && !i.isEditable() && i.isVisibleToUser() ? fits(i, text) : "").put(i.getInputType()));
        for (int k = 0; k < i.getChildCount(); k++) { AccessibilityNodeInfo c = i.getChild(k); if (c != null) walk(c, depth + 1, l, out, cut); }
    }
    /** What can be read of a text that is cut off; empty when all of it shows, or when the app does not say where its letters are. */
    static String fits(AccessibilityNodeInfo i, String text) {
        String key = AccessibilityNodeInfo.EXTRA_DATA_TEXT_CHARACTER_LOCATION_KEY; if (!i.getAvailableExtraData().contains(key)) return "";
        int n = Math.min(text.length(), 1000), gone = 0, worst = 0; Bundle b = new Bundle(); b.putInt(AccessibilityNodeInfo.EXTRA_DATA_TEXT_CHARACTER_LOCATION_ARG_START_INDEX, 0); b.putInt(AccessibilityNodeInfo.EXTRA_DATA_TEXT_CHARACTER_LOCATION_ARG_LENGTH, n);
        if (!i.refreshWithExtraData(key, b)) return ""; Parcelable[] p = i.getExtras().getParcelableArray(key); if (p == null || p.length < n) return ""; StringBuilder left = new StringBuilder();
        for (int k = 0; k < n; k++) {
            char c = text.charAt(k); RectF q = (RectF) p[k], was = k > 0 ? (RectF) p[k - 1] : null; // older Androids pile the missing letters up in one place
            if (q != null && q.width() > 0.5f && (was == null || q.left != was.left || q.top != was.top)) { left.append(c); gone = 0; continue; } if (Character.isWhitespace(c)) { left.append(c); continue; }
            // Signs that belong to the letter before them, as in Hindi or in an emoji, have no width of their own: only a whole run of them means something is missing.
            if (c < 128 && Character.isLetterOrDigit(c)) gone += Character.isDigit(c) ? 4 : 2; else if (Character.isLetter(c)) gone++; worst = Math.max(worst, gone);
        }
        return worst > 3 ? left.toString().trim() + "\u2026" : "";
    }
    /** A small grey copy of the screen without the top bar, to tell whether a picture or a game changed. */
    static void look(JSONObject r) throws Exception {
        Bitmap b = ui.takeScreenshot(); if (b == null) return; Bitmap c = b.copy(Bitmap.Config.ARGB_8888, false), s = Bitmap.createScaledBitmap(c, 32, 64, true); byte[] g = new byte[32 * 62]; int[] p = new int[32 * 64]; s.getPixels(p, 0, 32, 0, 0, 32, 64);
        for (int k = 0; k < g.length; k++) { int v = p[k + 64]; g[k] = (byte) (((v >> 16 & 255) + (v >> 8 & 255) + (v & 255)) / 3); } r.put("grey", Base64.encodeToString(g, Base64.NO_WRAP));
    }
    static void apps(JSONObject r) throws Exception {
        Class<?> t = Class.forName("android.app.ActivityThread"); Object me = t.getMethod("systemMain").invoke(null); PackageManager m = ((Context) t.getMethod("getSystemContext").invoke(me)).getPackageManager(); JSONArray l = new JSONArray();
        for (ResolveInfo i : m.queryIntentActivities(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)) l.put(new JSONArray().put(i.activityInfo.packageName).put(i.activityInfo.name).put(s(i.loadLabel(m)))); r.put("apps", l);
    }
}
