"""Exercise both directions and filter resets in the 10,000-book template."""
import reading_list as library


TITLES = (
    "Salt and Stars, Ada Reed", "The Long Crossing, Evan Grey", "A Quiet Island, Lina Park",
    "Paper Moons, James Bell", "North of June, Mina Hart", "The Last Orchard, Owen Lee",
    "Wild Harbour, Ria Moss", "Blue Hour, Leo Wells",
)


def selected(screen):
    return next(n["name"] for n in screen if n["role"] == "ToggleButton"
                and n["name"] in library.FILTERS and n["checked"])


def numbers(screen):
    return [int(n["name"].split(".", 1)[0]) for n in library.books(screen)]


def first(filter_name):
    return 2 if filter_name == "To read" else 1


def choices(screen):
    current = selected(screen)
    rows = numbers(screen)
    if rows[-1] < 9997:
        yield dict(action="swipe", role="ListView", direction="up")
    if rows[0] > first(current):
        yield dict(action="swipe", role="ListView", direction="down")
    # Reach beyond the initial viewport before occasionally changing filters.
    if rows[0] > rows[-1] - rows[0]:
        for name in library.FILTERS:
            if name != current:
                yield library.tap(name)


def check(before, action, screen):
    library.check(before, action, screen)
    current = selected(screen)
    rows = numbers(screen)
    require = library.require
    require(library.count(screen) == 2500, "Scrolling must preserve the read count")
    require(rows and 1 <= rows[0] <= rows[-1] <= 10000, "Invalid book number")
    for number, item in zip(rows, library.books(screen)):
        require(item["name"] == f"{number}. {TITLES[(number - 1) % len(TITLES)]}",
                "Virtual row has the wrong title or author")
        require(item["checked"] == (number % 4 == 1), "Virtual row has the wrong read state")
    expected = [n for n in range(rows[0], rows[-1] + 1) if current == "All"
                or (n % 4 == 1) == (current == "Finished")]
    require(rows == expected, "Missing row inside the viewport")
    if before is None or action["action"] == "tap":
        require(rows[0] == first(current), "Filter must reset the list to the top")
    else:
        require(current == selected(before), "Swiping changed the selected filter")
        advanced = rows[0] > numbers(before)[0]
        require(advanced == (action["direction"] == "up"), "List moved in the wrong direction")
