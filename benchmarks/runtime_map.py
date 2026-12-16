"""Estimate which parts of a Rune checkout contributed to an MSVC runtime build."""
from collections import Counter, defaultdict
import re


def core_methods(checkout):
    # Many Rust symbols omit the module containing an inherent impl. Accept a
    # match only if all definitions in the source tree agree on the subsystem.
    root = checkout / "crates/rune/src/runtime"
    impl = re.compile(r"^impl (?:[\w:]+::)?RuntimeCore\s*\{(.*?)^\}", re.M | re.S)
    fn = re.compile(r"^    (?:pub(?:\([^)]*\))? )?(?:(?:async|unsafe|const) )*fn (\w+)", re.M)
    locations = defaultdict(set)
    for path in root.rglob("*.rs"):
        parts = path.relative_to(root).with_suffix("").parts
        if any(p == "tests" or p.endswith("_tests") for p in parts):
            continue
        for block in impl.findall(path.read_text(encoding="utf8")):
            for method in fn.findall(block):
                locations[method].add(parts[0])
    if not locations:
        raise ValueError("Expected the Rune checkout used for this build with RuntimeCore sources")
    return {name: next(iter(paths)) for name, paths in locations.items() if len(paths) == 1}


def summarize(symbols, methods):
    """Partition the existing rune::runtime estimate without counting a span twice."""
    totals = Counter()
    functions = Counter()
    cleanup = 0
    for size, name in symbols:
        # rustfilt retains the MSVC wrapper around a cleanup handler.
        if name.startswith("?dtor$"):
            cleanup += size
            name = name.partition("@?0?")[2].split("@", 1)[0]
        core = re.match(r"<rune::runtime::RuntimeCore>::(\w+)", name)
        module = re.match(r"<?rune::runtime::([a-z_]\w*)::", name)
        if core:
            group = methods.get(core[1], "unresolved method")
            functions[core[1]] += size
        elif module:
            group = module[1]
        else:
            # Includes e.g. a Vec whose element type happens to be in runtime.
            group = "other or type reference"
        totals[group] += size
    return dict(subsystems=dict(totals.most_common()), msvc_cleanup_bytes=cleanup,
                largest_core_methods=dict(functions.most_common(15)))
