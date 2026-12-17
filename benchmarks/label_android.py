"""Launch the installed single-label fixture and verify its accessible text and status bar inset."""
import argparse
import json
import re
import time
from xml.etree import ElementTree

from android import Device, bounds

PACKAGE = "dev.birlinn.labelprobe1612.dev"
ACTIVITY = PACKAGE + "/dev.birlinn.host.BirlinnActivity"


def status_height(report):
    # Look at the top edge of the primary display on the portrait test emulator.
    match = re.search(r"type=statusBars frame=\[0,0\]\[\d+,(\d+)\] visible=true", report)
    if not match:
        raise ValueError("Expected a visible top status bar on a portrait Android 16 display")
    return int(match[1])


def visible_label(xml, inset):
    start, end = xml.find("<hierarchy"), xml.find("</hierarchy>")
    if start < 0 or end < start:
        return None
    tree = ElementTree.fromstring(xml[start:end + len("</hierarchy>")])
    for node in tree.iter("node"):
        if node.get("package") != PACKAGE or node.get("content-desc") != "Reading list":
            continue
        left, top, right, bottom = bounds(node)
        if 0 <= left < right and inset <= top < bottom:
            return left, top, right, bottom
    return None


def check(device):
    device.launch()
    inset = status_height(device.shell("dumpsys window displays"))
    # The provider can publish the root before the first text node.
    for _ in range(3):
        device.foreground()
        rect = visible_label(device.run("exec-out", "uiautomator", "dump", "/dev/stdout"), inset)
        if rect:
            return dict(status_bar_bottom=inset, label=rect)
        time.sleep(0.5)
    raise RuntimeError("No accessible Reading list label below the status bar")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", required=True)
    args = parser.parse_args()
    print(json.dumps(check(Device(args.device, ACTIVITY))))
