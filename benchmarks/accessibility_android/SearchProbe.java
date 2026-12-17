package dev.birlinn.benchprobe;

import android.app.Instrumentation;
import android.app.UiAutomation;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import java.util.TreeMap;
import java.util.regex.Pattern;
import org.json.JSONArray;
import org.json.JSONObject;

/** Time externally injected keys until the first two visible, accessible books are correct. */
public final class SearchProbe extends Instrumentation {
    private static final Pattern BOOK = Pattern.compile("^(\\d+)[. ]\\s*\\p{L}.*", Pattern.DOTALL);
    private static final Pattern TOTAL = Pattern.compile("\\d+ read");
    private final TreeMap<Integer, Integer> rows = new TreeMap<>();
    private final Rect field = new Rect();
    private UiAutomation ui;
    private String target;
    private boolean focused;
    private int pairs;

    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        target = args.getString("app");
        pairs = Integer.parseInt(args.getString("pairs", "12"));
        start();
    }

    private AccessibilityNodeInfo root() {
        ui.clearCache();
        AccessibilityNodeInfo node = ui.getRootInActiveWindow();
        if (node != null && !target.equals(String.valueOf(node.getPackageName())))
            throw new AssertionError("target lost focus");
        return node;
    }

    private void scan(AccessibilityNodeInfo node) {
        if (node == null || !target.equals(String.valueOf(node.getPackageName()))) return;
        Rect r = new Rect();
        node.getBoundsInScreen(r);
        if (node.isVisibleToUser() && !r.isEmpty()) {
            if (node.isEditable() || "android.widget.EditText".equals(String.valueOf(node.getClassName()))) {
                field.set(r);
                focused = node.isFocused();
            }
            for (CharSequence value : new CharSequence[]{node.getContentDescription(), node.getText()}) {
                if (value == null) continue;
                var m = BOOK.matcher(value);
                if (m.matches() && !TOTAL.matcher(value).matches())
                    rows.put(r.top, Integer.parseInt(m.group(1)));
            }
        }
        for (int i = 0; i < node.getChildCount() && rows.size() < 2; i++)
            scan(node.getChild(i));
    }

    private int waitFor(int first, int second, boolean needsFocus) {
        long limit = SystemClock.uptimeMillis() + 5000;
        int polls = 0;
        do {
            ++polls;
            rows.clear();
            field.setEmpty();
            focused = false;
            scan(root());
            if (!field.isEmpty() && (!needsFocus || focused) && rows.size() == 2
                    && rows.firstEntry().getValue() == first && rows.lastEntry().getValue() == second)
                return polls;
            SystemClock.sleep(4);
        } while (SystemClock.uptimeMillis() < limit);
        throw new AssertionError("expected " + first + "," + second + " got " + rows
            + " field=" + field + " focused=" + focused);
    }

    private void tapField() {
        long t = SystemClock.uptimeMillis();
        for (int action : new int[]{MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP}) {
            MotionEvent tap = MotionEvent.obtain(t, SystemClock.uptimeMillis(), action,
                field.centerX(), field.centerY(), 0);
            tap.setSource(InputDevice.SOURCE_TOUCHSCREEN);
            boolean sent = ui.injectInputEvent(tap, true);
            tap.recycle();
            if (!sent) throw new AssertionError("tap rejected");
            SystemClock.sleep(60);
        }
    }

    private JSONObject measure(boolean clear) throws Exception {
        SystemClock.sleep(225);
        waitFor(clear ? 3 : 1, clear ? 11 : 2, true);
        int code = clear ? KeyEvent.KEYCODE_DEL : KeyEvent.KEYCODE_Q;
        long t = SystemClock.uptimeMillis();
        long start = SystemClock.elapsedRealtimeNanos();
        for (int action : new int[]{KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            KeyEvent event = new KeyEvent(t, SystemClock.uptimeMillis(), action, code, 0, 0,
                KeyCharacterMap.VIRTUAL_KEYBOARD, 0, 0, InputDevice.SOURCE_KEYBOARD);
            if (!ui.injectInputEvent(event, false)) throw new AssertionError("key rejected");
        }
        int polls = waitFor(clear ? 1 : 3, clear ? 2 : 11, true);
        long elapsed = SystemClock.elapsedRealtimeNanos() - start;
        return new JSONObject().put("ns", elapsed).put("polls", polls);
    }

    @Override public void onStart() {
        Bundle out = new Bundle();
        try {
            if (android.os.Build.VERSION.SDK_INT < 34)
                throw new AssertionError("The search probe needs API 34 to refresh the UI tree");
            if (target == null || pairs < 1 || pairs > 100) throw new AssertionError("bad arguments");
            ui = getUiAutomation(UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES);
            waitFor(1, 2, false);
            tapField();
            waitFor(1, 2, true);
            SystemClock.sleep(650);
            measure(false);
            measure(true);
            JSONArray input = new JSONArray(), clear = new JSONArray();
            for (int i = 0; i < pairs; i++) {
                input.put(measure(false));
                clear.put(measure(true));
            }
            out.putString("samples", new JSONObject().put("type", input).put("clear", clear).toString());
            finish(-1, out);
        } catch (Exception | AssertionError e) {
            out.putString("failure", e.toString());
            finish(0, out);
        }
    }
}
