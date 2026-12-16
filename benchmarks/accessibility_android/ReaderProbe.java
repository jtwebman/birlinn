package dev.birlinn.benchprobe;

import android.app.Instrumentation;
import android.app.UiAutomation;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

public final class ReaderProbe extends Instrumentation {
    private UiAutomation automation;
    private String target;
    private final StringBuilder report = new StringBuilder();

    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        target = args.getString("app", "dev.birlinn.benchbooks.dev");
        start();
    }

    private AccessibilityNodeInfo find(AccessibilityNodeInfo node, String label) {
        if (node == null || !target.equals(String.valueOf(node.getPackageName()))) return null;
        if (label.equals(String.valueOf(node.getContentDescription())) ||
            label.equals(String.valueOf(node.getText()))) return node;
        for (int i = 0; i < node.getChildCount(); ++i) {
            AccessibilityNodeInfo found = find(node.getChild(i), label);
            if (found != null) return found;
        }
        return null;
    }

    @SuppressWarnings("deprecation")
    private Boolean checkedState(AccessibilityNodeInfo node) {
        if (android.os.Build.VERSION.SDK_INT < 36) return node.isChecked();
        int state = node.getChecked();
        if (state == AccessibilityNodeInfo.CHECKED_STATE_PARTIAL) return null;
        return state == AccessibilityNodeInfo.CHECKED_STATE_TRUE;
    }

    private AccessibilityNodeInfo expect(String name, Boolean checked) {
        long end = SystemClock.uptimeMillis() + 6500;
        while (SystemClock.uptimeMillis() < end) {
            AccessibilityNodeInfo node = find(automation.getRootInActiveWindow(), name);
            if (node != null && (checked == null || (node.isCheckable() && checked.equals(checkedState(node))))) {
                report.append(name).append(" [").append(node.getClassName()).append("] ");
                if (node.isCheckable()) report.append("checked=").append(checkedState(node)).append(" ");
                return node;
            }
            SystemClock.sleep(150);
        }
        throw new AssertionError("Missing or incorrect state for " + name);
    }

    private void activate(String name, boolean state) {
        AccessibilityNodeInfo node = expect(name,state);
        boolean click = node.getActionList().contains(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK);
        report.append("clickable=").append(node.isClickable()).append(" action=").append(click).append(" ");
        if (!click || !node.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
            throw new AssertionError("No working click action for " + name);
        }
    }

    @Override public void onStart() {
        Bundle out = new Bundle();
        int result = 0;
        try {
            automation = getUiAutomation(UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES);
            expect("2500 read",null);
            expect("Search books",null);
            activate("1. Salt and Stars, Ada Reed",true);
            expect("2499 read",null);
            expect("1. Salt and Stars, Ada Reed",false);
            activate("Finished",false);
            expect("Finished",true);
            expect("5. North of June, Mina Hart",true);
            report.append("PASS");
            result = -1;
        } catch (Throwable error) {
            report.append("FAIL ").append(error);
        } finally {
            out.putString("result",report.toString());
            finish(result,out);
        }
    }
}
