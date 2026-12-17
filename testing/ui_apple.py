"""Experimental native Appium sessions. The caller owns the session and test app."""
from hashlib import sha256
from http.client import HTTPConnection
import json
import re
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
        attr = next((key for key in ("label", "title", "name", "identifier")
                     if n.get(key)), None)
        if not attr and kind == "StaticText" and n.get("value"):
            attr = "value"
        if role and (attr or role == "ListView"):
            x, y, w, h = (float(n.get(k, "0")) for k in ("x", "y", "width", "height"))
            name = n.get(attr, "") if attr else ""
            value = n.get("value", "")
            if role == "Button" and value.casefold() in ("on", "off", "checked", "unchecked"):
                role = "ToggleButton"
            selector = "//XCUIElementType" + kind
            if attr:
                selector += f"[@{attr}={literal(name)}]"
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

    def read(self):
        self.foreground()
        nodes = controls(self.request("source"))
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
        elif action["action"] == "swipe":
            self.execute("swipe", elementId=element, direction=action.get("direction", "up"))
        else:
            if self.request("element/active").get(ELEMENT) != element:
                raise RuntimeError("The editor lost focus")
            text = action["text"] if action["action"] == "type" else "\ue003"
            self.request(path + "value", dict(text=text))
