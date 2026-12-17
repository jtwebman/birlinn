"""Check a Birlinn reading-list edit, filter and search on an unlocked Android phone."""
import argparse
import json
import re
from xml.etree import ElementTree as ET

from android import APPS, Device, bounds


def controls(d):
    d.foreground()
    xml = d.run("exec-out", "uiautomator", "dump", "/dev/stdout")
    start, end = xml.find("<hierarchy"), xml.find("</hierarchy>")
    if start < 0 or end < start:
        return {}
    nodes = {}
    for node in ET.fromstring(xml[start:end + len("</hierarchy>")]).iter("node"):
        name = node.get("content-desc")
        if name and node.get("package") == d.package:
            left, top, right, bottom = bounds(node)
            if left < right and top < bottom:
                nodes[name] = node
    return nodes


def rows(nodes):
    visible = [(bounds(node)[1], int(m[1])) for name, node in nodes.items()
               if (m := re.match(r"(\d+)\. ", name))]
    return [number for top, number in sorted(visible)]


def expect(d, check, description):
    for _ in range(4):
        nodes = controls(d)
        if check(nodes):
            return nodes
    raise RuntimeError("Missing reading-list state after " + description)


def tap(d, node):
    left, top, right, bottom = bounds(node)
    d.gesture(f"input tap {(left + right) // 2} {(top + bottom) // 2}")


def workflow(d):
    first = "1. Salt and Stars, Ada Reed"
    field = "Search books"
    d.launch()
    initial = expect(d, lambda n: "2500 read" in n and first in n and n[first].get("checked") == "true",
                     "launch")
    tap(d, initial[first])
    edited = expect(d, lambda n: "2499 read" in n and "Finished" in n and first in n
                    and n[first].get("checked") == "false", "toggling book 1")
    tap(d, edited["Finished"])
    filtered = expect(d, lambda n: rows(n)[:3] == [5, 9, 13] and field in n, "selecting Finished")
    tap(d, filtered[field])
    expect(d, lambda n: field in n and n[field].get("focused") == "true", "focusing search")
    d.gesture("input text June")
    matches = expect(d, lambda n: field in n and n[field].get("text") == "June"
                     and rows(n)[:3] == [5, 13, 21], "searching for June")
    return dict(read_before=2500, read_after=2499, finished=rows(filtered)[:3],
                query="June", results=rows(matches)[:3])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", required=True)
    args = parser.parse_args()
    print(json.dumps(workflow(Device(args.device, APPS["Birlinn"])), indent=2))
