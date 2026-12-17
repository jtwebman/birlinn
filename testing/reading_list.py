"""Set SAMPLE_LIBRARY to match the app's sample-library Cargo feature."""
import re
from birlinn_ui import main


FILTERS = ("All", "To read", "Finished")
SAMPLE_LIBRARY = True


def books(screen):
    return [n for n in screen if n["role"] == "ToggleButton" and re.match(r"^\d+\. ", n["name"])]


def count(screen):
    return next((int(n["name"].split()[0]) for n in screen
                 if re.fullmatch(r"\d+ read", n["name"])), None)


def editor(screen):
    fields = [n for n in screen if n["role"] == "EditText" and n["name"] == "Search books"]
    if len(fields) != 1:
        raise AssertionError("Expected one book search field")
    return fields[0]


def tap(name):
    return dict(action="tap", role="ToggleButton", name=name)


def choices(screen):
    field = editor(screen)
    if field.get("focused"):
        if field["value"]:
            yield dict(action="backspace")
        else:
            yield dict(action="type", text="June")
            yield dict(action="type", text="q")
        if count(screen) is None:
            yield dict(action="back")
            return
    else:
        yield dict(action="tap", name="Search books", role="EditText")
    for n in screen:
        if n["role"] == "ToggleButton" and n["name"] in FILTERS and not n["checked"]:
            yield tap(n["name"])
    visible = books(screen)
    if len(visible) >= 3:
        yield tap(visible[1]["name"])
        # Each original title/read-state pair repeats 1,250 times. A filtered
        # search matching only edited books may fit entirely in the viewport.
        original_match = any(row["checked"] == (int(row["name"].split(".")[0]) % 4 == 1)
                             for row in visible)
        if SAMPLE_LIBRARY and original_match and any(n["role"] == "ListView" for n in screen):
            yield dict(action="swipe", role="ListView", direction="up")


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def check(before, action, screen):
    field = editor(screen)
    query = field["value"].casefold()
    filters = [n for n in screen if n["role"] == "ToggleButton" and n["name"] in FILTERS]
    selected = [n["name"] for n in filters if n["checked"]]
    require(len(filters) == 3 and len(selected) == 1, "Exactly one filter must be selected")
    visible = books(screen)
    numbers = [int(n["name"].split(".")[0]) for n in visible]
    require(numbers == sorted(set(numbers)), "Visible rows must be unique and in order")
    require(bool(visible) != any(n["name"] == "No matching books" for n in screen),
            "Show either books or the empty state")
    for row in visible:
        require(query in row["name"].split(". ", 1)[1].casefold(), "Stale search result")
        if selected[0] != "All":
            require(row["checked"] == (selected[0] == "Finished"), "Row violates the active filter")
    if before is None:
        expected = 2500 if SAMPLE_LIBRARY else 2
        require(count(screen) == expected and numbers[:2] == [1, 2], "Expected a fresh library")
        return
    kind = action["action"]
    if kind == "tap":
        name = action["name"]
        if name in FILTERS:
            require(selected == [name], "Filter did not change")
        elif name == "Search books":
            require(field.get("focused"), "Search did not get focus")
        else:
            old = next(n for n in books(before) if n["name"] == name)
            require(count(screen) == count(before) + (-1 if old["checked"] else 1),
                    "The read count must change by one")
            if selected[0] == "All":
                require(any(n["name"] == name and n["checked"] != old["checked"] for n in visible),
                        "Book did not toggle")
            else:
                require(all(n["name"] != name for n in visible),
                        "Toggled book should leave the filtered list")
    elif kind in ("type", "backspace"):
        old = editor(before)["value"]
        expected = old[:-1] if kind == "backspace" else old + action["text"]
        require(field["value"] == expected, "Unexpected search field value")
    elif kind == "swipe":
        require(visible and visible[0]["name"] != books(before)[0]["name"], "List did not advance")
    elif kind == "back":
        require(field["value"] == editor(before)["value"] and count(screen) is not None,
                "Back should dismiss the keyboard and keep the query")


if __name__ == "__main__":
    main(choices, check)
