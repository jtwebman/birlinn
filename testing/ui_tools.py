"""Compact screen updates and bounded reduction of user journeys."""
import difflib
import hashlib
import itertools
import json
import math

from birlinn_ui import Diverged, PropertyFailure, exercise, write_snapshot


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def changes(old, new):
    """Emit right-to-left splices, so every index refers to the old screen."""
    matcher = difflib.SequenceMatcher(None, list(map(encode, old)), list(map(encode, new)),
                                      autojunk=False)
    return [dict(index=i, remove=j - i, insert=new[k:l])
            for op, i, j, k, l in reversed(matcher.get_opcodes()) if op != "equal"]


def revision(screen):
    return hashlib.sha256(encode(screen).encode()).hexdigest()[:16]


def update_screen(path, target, screen):
    if path is None:
        return dict(screen=screen)
    snapshot = dict(screen=screen, revision=revision(screen))
    result = snapshot
    if path.exists():
        old = json.loads(path.read_text(encoding="utf8"))
        if not isinstance(old, dict) or old.get("format") != "birlinn-ui-1" or old.get("target") != target:
            raise ValueError("Use a separate state file for each app and device")
        if old["revision"] != revision(old["screen"]):
            raise ValueError("Invalid screen cache. Start with a fresh state path")
        delta = dict(changes=changes(old["screen"], screen),
                     base=old["revision"], revision=snapshot["revision"])
        if len(encode(delta)) < len(encode(snapshot)):
            result = delta
    write_snapshot(path, encode(dict(format="birlinn-ui-1", target=target, **snapshot)))
    return result


def candidates(current):
    """Try large removals first, down to removing individual steps."""
    n = len(current)
    if n:
        yield []
    partitions = 2
    while n > 1:
        for i in range(partitions):
            start, end = i * n // partitions, (i + 1) * n // partitions
            yield current[:start] + current[end:]
        if partitions == n:
            break
        partitions = min(n, partitions * 2)


def reduce_failure(driver, choices, check, trace, budget):
    """Require the same failed check, including its message, on a fresh launch."""
    if driver.activity != trace["activity"] or trace.get("status") != "failed" or not trace.get("property"):
        raise ValueError("Expected a property failure recorded for this activity")
    if budget < 1:
        raise ValueError("Use a positive trial budget")
    actions = [event["action"] for event in trace["events"]]
    tried = set()
    best = None

    def attempt(seq):
        nonlocal best
        tried.add(encode(seq))
        trial = {}
        try:
            exercise(driver, choices, check, seed=trace["seed"], steps=len(seq), replay=seq,
                     journal=trial.update, preset=trace.get("preset"))
        except Diverged:
            return False
        except PropertyFailure:
            if (trial.get("property") == trace["property"] and trial["failure"] == trace["failure"]):
                best = trial
                return True
        return False

    if not attempt(actions):
        raise ValueError("The original failure did not reproduce on a fresh launch")
    while len(tried) < budget and best["events"]:
        before = [e["action"] for e in best["events"]]
        for seq in candidates(before):
            if len(tried) >= budget:
                break
            if encode(seq) not in tried and attempt(seq):
                break
        else:
            break

    # For short cases, certify the minimum over subsequences of the original journey.
    # A local minimum is sufficient when exploring all shorter cases would be too costly.
    remaining = len(best["events"])
    certified = True
    for length in range(remaining):
        if math.comb(len(actions), length) > budget * 4:
            certified = False
            break
        for seq in itertools.combinations(actions, length):
            if encode(seq) in tried:
                continue
            if len(tried) >= budget:
                certified = False
                break
            if attempt(seq):
                break
        if not certified or len(best["events"]) <= length:
            break
    best["reduction"] = dict(original_steps=len(actions), steps=len(best["events"]),
                             trials=len(tried), minimum_subsequence=certified)
    return best
