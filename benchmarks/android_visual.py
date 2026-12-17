"""Check cover movement separately from timed Android swipes. Requires Pillow."""
import io
import subprocess
import time


COVERS = ((27, 100, 91), (147, 72, 57), (52, 75, 121), (110, 66, 109))


def cover_bands(image):
    """Record the dominant cover color on each scan line in the body of the list."""
    from PIL import Image

    w, h = image.size
    body = image.crop((0, h // 3, w // 2, 3 * h // 4))
    pixels = body.convert("RGB").resize((64, 128), Image.Resampling.NEAREST)
    palette = {}
    for _, rgb in pixels.getcolors(64 * 128):
        for k, cover in enumerate(COVERS, 1):
            if max(abs(a - b) for a, b in zip(rgb, cover)) <= 6:
                palette[rgb] = k
                break
    bands = []
    for y in range(pixels.height):
        counts = [0] * 5
        for x in range(pixels.width):
            k = palette.get(pixels.getpixel((x, y)))
            if k:
                counts[k] += 1
        bands.append(counts.index(max(counts)) if max(counts) >= 3 else 0)
    return bands


def compare_bands(previous, current):
    changed = sum(a != b for a, b in zip(previous, current, strict=True))
    colors = len(set(current) - {0})
    return dict(cover_colors=colors, changed_lines=changed,
                moving=colors >= 2 and changed >= len(current) // 10)


def capture(d, size):
    from PIL import Image

    d.foreground()
    for attempt in range(5):
        p = subprocess.run([d.adb, "-s", d.serial, "exec-out", "screencap", "-p"],
                           capture_output=True, timeout=10)
        if p.returncode == 0:
            break
        if attempt == 4:
            raise RuntimeError("Android screenshot failed: " + p.stderr.decode(errors="replace"))
        d.foreground()
        time.sleep(.1)
    d.foreground()
    with Image.open(io.BytesIO(p.stdout)) as image:
        if image.size != size:
            raise ValueError("Screen dimensions changed during capture")
        return cover_bands(image)


def visual_drag(d, width, height, visible):
    d.launch()
    if width >= height or visible(d)[0] != 1:
        raise ValueError("Expected the initial list on a portrait phone")
    previous = capture(d, (width, height))
    if len(set(previous) - {0}) < 2:
        raise ValueError("Could not identify book covers before dragging")
    duration_ms = 5000
    swipe = f"input swipe {width // 2} {height * 3 // 4} {width // 2} {height * 3 // 8} {duration_ms}"
    samples = []
    start = time.monotonic()
    with subprocess.Popen([d.adb, "-s", d.serial, "shell", d.focus_check + " && " + swipe]) as p:
        for delay in (.8, 2.2, 3.6):
            time.sleep(max(0, start + delay - time.monotonic()))
            begin = time.monotonic() - start
            current = capture(d, (width, height))
            end = time.monotonic() - start
            if p.poll() is not None or end * 1000 >= duration_ms:
                raise RuntimeError(f"Could not sample during contact at {end:.2f}s")
            samples.append(dict(start_s=round(begin, 3), end_s=round(end, 3),
                                **compare_bands(previous, current)))
            previous = current
        if p.wait(timeout=10):
            raise RuntimeError("Android swipe failed")
    after = visible(d)[0]
    return dict(duration_ms=duration_ms, samples=samples, first_visible_after=after,
                passed=after > 1 and all(s["moving"] for s in samples))
