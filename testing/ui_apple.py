"""Experimental native Appium sessions. The caller owns the session and test app."""
from hashlib import sha256
from http.client import HTTPConnection
import json
import re
import time
from urllib.parse import quote
from xml.etree import ElementTree as ET

from ui_desktop import Desktop


ELEMENT = "element-6066-11e4-a52e-4f735466cecf"
ROLES = {"TextField": "EditText", "SearchField": "EditText", "TextView": "EditText",
         "ScrollView": "ListView", "Table": "ListView", "CollectionView": "ListView",
         "StaticText": "Text", "Switch": "ToggleButton", "CheckBox": "ToggleButton",
         "Toggle": "ToggleButton", "Button": "Button", "Link": "Link"}


def literal(text):
    if "'" not in text:
        return "'" + text + "'"
    return 'concat(' + ', "\'", '.join("'" + part + "'" for part in text.split("'")) + ')'


def controls(xml):
    def visit(n):
        kind = n.get("type", n.tag).removeprefix("XCUIElementType")
        if (kind in ("SecureTextField", "Keyboard", "MenuBar", "StatusBar")
                or n.get("visible") == "false" or n.get("displayed") == "false"):
            return
        role = ROLES.get(kind)
        if kind == "Group" and len(n) == 0:
            role = "Text"  # Mac exposes role("status") text as a titled leaf AXGroup
        # iOS Rune publishes no scroll container. It clips offscreen rows to 0x0 frames
        # under its host view, so a host with clipped rows is the list to swipe.
        clipped = kind == "Other" and not n.get("name") and any(c.get("width") == "0" for c in n)
        if clipped:
            role = "ListView"
        attr = next((key for key in ("label", "title", "name", "identifier")
                     if n.get(key)), None)
        if not attr and kind == "StaticText" and n.get("value"):
            attr = "value"
        if role and (attr or role == "ListView"):
            x, y, w, h = (float(n.get(k, "0")) for k in ("x", "y", "width", "height"))
            if clipped:
                # Drag over the visible rows, not the header above them. Rows sit beside
                # the clipped ones and share the most common type and width.
                kids = list(n)
                shape = lambda c: (c.tag, c.get("width"))
                edges = [shape(c) for i, c in enumerate(kids) if c.get("width") != "0" and
                         any(k.get("width") == "0" for k in kids[max(i - 1, 0):i + 2])]
                common = max(edges, key=[shape(c) for c in kids].count, default=None)
                rows = [c for c in kids if shape(c) == common]
                if rows:
                    top = min(float(c.get("y", "0")) for c in rows)
                    h = max(float(c.get("y", "0")) + float(c.get("height", "0")) for c in rows) - top
                    y = top
            name = n.get(attr, "") if attr else ""
            value = n.get("value", "")
            if role == "Button" and value.casefold() in ("on", "off", "checked", "unchecked"):
                role = "ToggleButton"
            selector = "//XCUIElementType" + kind
            if attr:
                selector += f"[@{attr}={literal(name)}]"
            if clipped:
                selector += '[*[@width="0"]]'
            item = dict(role=role, name=name, _rect=(x, y, x+w, y+h), _selector=selector)
            if role == "ToggleButton":
                item["checked"] = value.casefold() in ("on", "1", "true", "checked")
            if role == "EditText":
                item["value"] = value
            if n.get("enabled") == "false":
                item["disabled"] = True
            if n.get("focused") == "true" or n.get("hasKeyboardFocus") == "true":
                item["focused"] = True
            if w > 0 and h > 0:
                yield item
        for child in n:
            yield from visit(child)

    return list(visit(ET.fromstring(xml)))


class Apple(Desktop):
    def __init__(self, args):
        if args.pid is not None or args.exe is not None:
            raise ValueError("Use --session and --bundle for an Apple test session")
        if not re.fullmatch(r"[a-zA-Z0-9_-]+", args.session or "") or not args.bundle:
            raise ValueError("Provide an Appium --session ID and app --bundle ID")
        if not 1 <= args.appium_port <= 65535:
            raise ValueError("Invalid Appium port")
        self.child = None
        self.bundle = args.bundle
        self.activity = f"{args.platform}:{args.bundle}"
        self.state_id = sha256(f"{args.appium_port}/{args.session}".encode()).hexdigest()[:16]
        self.port = args.appium_port
        self.path = f"/session/{args.session}/"
        self.ios = args.platform == "ios"
        caps = self.request("appium/capabilities")
        caps = caps.get("capabilities", caps)
        driver = caps.get("appium:automationName", caps.get("automationName", ""))
        # Mac2's W3C platform name is "Mac". The CLI spells this target "macos".
        platforms = ("ios",) if self.ios else ("mac", "macos")
        if (caps.get("appium:bundleId", caps.get("bundleId")) != self.bundle
                or driver.casefold() != ("xcuitest" if self.ios else "mac2")
                or caps.get("platformName", "").casefold() not in platforms):
            raise ValueError("Appium session does not match the platform, driver and test bundle")

    def request(self, path, body=None):
        # Connect only to the local test server. Never follow a redirect or use a proxy.
        conn = HTTPConnection("127.0.0.1", self.port, timeout=45)
        try:
            conn.request("GET" if body is None else "POST", self.path + path,
                         None if body is None else json.dumps(body), {"Content-Type": "application/json"})
            response = conn.getresponse()
            if not 200 <= response.status < 300:
                raise RuntimeError(f"Appium {path} returned HTTP {response.status}")
            return json.loads(response.read())["value"]
        finally:
            conn.close()

    def execute(self, name, **params):
        command = ("mobile: " if self.ios else "macos: ") + name
        return self.request("execute/sync", dict(script=command, args=[params]))

    def foreground(self):
        if self.request("appium/context") != "NATIVE_APP":
            raise RuntimeError("Expected a native app context")
        if self.execute("queryAppState", bundleId=self.bundle) != 4:
            raise RuntimeError("Appium test app is no longer in the foreground")
        if self.ios and self.execute("activeAppInfo").get("bundleId") != self.bundle:
            raise RuntimeError("Unexpected foreground iOS app")

    def launch(self):
        if self.execute("queryAppState", bundleId=self.bundle) in (2, 3, 4):
            self.execute("terminateApp", bundleId=self.bundle)
        self.execute("launchApp", bundleId=self.bundle)

    def act(self, action, nodes=None):
        if action["action"] == "back" and self.ios:
            # iPhone has no system Back. Its job in the specs is closing the keyboard.
            self.foreground()
            self.execute("hideKeyboard")
            time.sleep(.12)
            return self.observe()
        return super().act(action, nodes)

    def has_focus(self, element, active):
        if self.ios:
            return element == active
        return self.request("element/" + quote(element, safe="") + "/attribute/focused") in (True, "true")

    def read(self):
        self.foreground()
        xml = self.request("source")
        nodes = controls(xml)
        # Neither driver writes editor focus into the source. iOS reports it as the active
        # element while the keyboard is up. Mac2 reports it as an attribute, but its
        # element IDs change between lookups.
        active = (self.request("element/active").get(ELEMENT)
                  if self.ios and "XCUIElementTypeKeyboard" in xml else None)
        for n in nodes:
            if n["role"] != "EditText" or (self.ios and not active):
                continue
            for e in self.request("elements", dict(using="xpath", value=n["_selector"])):
                if self.has_focus(e[ELEMENT], active):
                    n["focused"] = True
        self.foreground()
        return nodes

    def perform(self, action, node):
        self.foreground()
        found = self.request("elements", dict(using="xpath", value=node["_selector"]))
        if len(found) != 1:
            raise RuntimeError("Appium target changed or became ambiguous")
        element = found[0][ELEMENT]
        path = "element/" + quote(element, safe="") + "/"
        if not self.request(path + "enabled") or not self.request(path + "displayed"):
            raise RuntimeError("Appium target is no longer available")
        self.foreground()
        if action["action"] == "tap":
            self.request(path + "click", {})
        elif action["action"] == "swipe" and self.ios:
            # A flick's momentum varies by a row between runs. Drag slowly like Android does.
            left, top, right, bottom = node["_rect"]
            x, y = int(left + right) // 2, int(top + bottom) // 2
            offset = int(bottom - top) // 4 * (1 if action.get("direction", "up") == "up" else -1)
            self.request("actions", dict(actions=[dict(
                type="pointer", id="finger", parameters=dict(pointerType="touch"), actions=[
                    dict(type="pointerMove", duration=0, x=x, y=y + offset),
                    dict(type="pointerDown", button=0),
                    dict(type="pointerMove", duration=850, x=x, y=y - offset),
                    dict(type="pointerUp", button=0)])]))
        elif action["action"] == "swipe":
            self.execute("swipe", elementId=element, direction=action.get("direction", "up"))
        else:
            active = self.request("element/active").get(ELEMENT) if self.ios else None
            if not self.has_focus(element, active):
                raise RuntimeError("The editor lost focus")
            if self.ios:
                text = action["text"] if action["action"] == "type" else "\ue003"
                self.request(path + "value", dict(text=text))
            else:
                # Mac2 types W3C key codes as text. Press real keys: \x7f is XCUIKeyboardKeyDelete.
                keys = list(action["text"]) if action["action"] == "type" else ["\x7f"]
                self.execute("keys", elementId=element, keys=keys)
