"""Run with birlinn ui explore. Match the visible label in i18n/add.en.txt."""
import re


def choices(screen):
    yield {"action": "tap", "name": "Add one", "role": "Button"}


def count(screen):
    values = [int(match[1]) for item in screen
              if (match := re.fullmatch(r"Count · (\d+)", item["name"]))]
    if len(values) != 1:
        raise AssertionError("Expected one visible count")
    return values[0]


def check(before, action, screen):
    if before is None:
        if count(screen) != 0:
            raise AssertionError("Counter should start at zero")
    elif count(screen) != count(before) + 1:
        raise AssertionError("Each tap should add exactly one")
