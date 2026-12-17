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
    region_paths = Counter()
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
        for method in ("splice_retained", "expand_retained"):
            if f"rune::runtime::commit::measurement::Measurement>::{method}" in name:
                region_paths[method] += size
        totals[group] += size
    return dict(subsystems=dict(totals.most_common()), msvc_cleanup_bytes=cleanup,
                largest_core_methods=dict(functions.most_common(15)),
                retained_region_paths=dict(region_paths))


def linked_runtime(path, text_length, demangler, methods):
    """Follow named spans across all objects, including a single full-LTO object."""
    from sizes import code_spans, demangled_spans
    spans = (s for s in code_spans(path, text_length) if "runtime" in s[2])
    runtime = [(size, name) for size, _, name in demangled_spans(spans, demangler)
               if re.search(r"\brune::runtime::", name)]
    if not runtime:
        raise ValueError("Cannot identify Rune runtime symbols in this map")
    return dict(runtime_named_bytes=sum(size for size, _ in runtime),
                runtime_detail=summarize(runtime, methods))
