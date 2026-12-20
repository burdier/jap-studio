#!/usr/bin/env bash
# Quick repository health check: architectural boundaries,
# per-layer size budgets (excluding tests), and locale parity.
#
# Usage:
#   bash scripts/repo-health.sh               # full report (boundaries + budgets + locales)
#   bash scripts/repo-health.sh --top         # include list of priority files to split
#   bash scripts/repo-health.sh --changed     # check only files touched in git status/diff
#   bash scripts/repo-health.sh --boundaries  # boundaries and i18n parity only (fast for CI/check.sh)
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

exec python3 - "$@" <<'PY'
import json
import os
import re
import subprocess
import sys

args = set(sys.argv[1:])
ONLY_BOUNDARIES = "--boundaries" in args
SHOW_TOP = "--top" in args
ONLY_CHANGED = "--changed" in args

# Strict boundary rules: (base_path, list of (label, regex on code stripped of strings/comments))
BOUNDARY_RULES = [
    (
        "src/musical",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b|\bextern\s+crate\s+gpui\b"),
            ("cpal", r"\bcpal\s*::|\buse\s+cpal\b"),
            ("rustysynth", r"\brustysynth\s*::|\buse\s+rustysynth\b"),
            ("crate::ui", r"\bcrate::ui\b"),
            ("crate::audio", r"\bcrate::audio\b"),
        ],
    ),
    (
        "src/primitives",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b"),
            ("cpal", r"\bcpal\s*::|\buse\s+cpal\b"),
            ("crate::ui", r"\bcrate::ui\b"),
            ("crate::audio", r"\bcrate::audio\b"),
        ],
    ),
    (
        "src/devices",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b"),
            ("cpal", r"\bcpal\s*::|\buse\s+cpal\b"),
            ("crate::ui", r"\bcrate::ui\b"),
            ("crate::audio", r"\bcrate::audio\b"),
        ],
    ),
    (
        "src/audio",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b"),
            ("crate::ui", r"\bcrate::ui\b"),
        ],
    ),
    (
        "src/instruments",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b"),
            ("crate::ui", r"\bcrate::ui\b"),
        ],
    ),
    (
        "src/catalog",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b"),
            ("cpal", r"\bcpal\s*::|\buse\s+cpal\b"),
            ("crate::ui", r"\bcrate::ui\b"),
        ],
    ),
    (
        "src/explorer",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b"),
            ("cpal", r"\bcpal\s*::|\buse\s+cpal\b"),
            ("crate::ui", r"\bcrate::ui\b"),
        ],
    ),
    (
        "src/scripting",
        [
            ("gpui", r"\bgpui\s*::|\buse\s+gpui\b"),
            ("cpal", r"\bcpal\s*::|\buse\s+cpal\b"),
            ("crate::ui", r"\bcrate::ui\b"),
        ],
    ),
]

# Production line budgets (excluding #[cfg(test)] and *tests.rs) per layer:
# (id, display_name, prefixes, extensions, ideal_max, split_cap)
LAYERS = [
    ("lua-core", "Lua scripts (FX / MIDI / Tracks / Threads)", ["assets/scripts/components/", "assets/scripts/midi/", "assets/scripts/tracks/", "assets/scripts/hilos/"], (".lua",), 80, 150),
    ("lua-tools", "Interactive Lua tools", ["assets/scripts/tools/"], (".lua",), 200, 320),
    ("audio-rt", "RT audio engine (src/audio)", ["src/audio/", "src/audio.rs"], (".rs",), 300, 450),
    ("instruments", "Instrument state (src/instruments)", ["src/instruments/", "src/instruments.rs"], (".rs",), 300, 450),
    ("primitives", "DSP primitives (src/primitives)", ["src/primitives/", "src/primitives.rs", "src/component.rs"], (".rs",), 400, 550),
    ("devices", "DSP devices (src/devices)", ["src/devices/", "src/devices.rs"], (".rs",), 400, 550),
    ("musical", "Headless musical domain (src/musical)", ["src/musical/", "src/musical.rs"], (".rs",), 350, 450),
    ("project", "CRDT persistence & P2P (project/collab)", ["src/project/", "src/project.rs", "src/collaboration/"], (".rs",), 350, 450),
    ("host-core", "Rust scripting, Explorer & Catalog", ["src/scripting/", "src/scripting.rs", "src/explorer/", "src/catalog/", "src/catalog.rs", "src/actions/", "src/actions.rs", "src/paths.rs", "src/mcp.rs"], (".rs",), 250, 350),
    ("ui-views", "Declarative GPUI views (src/ui/views)", ["src/ui/views/"], (".rs",), 500, 700),
    ("ui-ctrl", "UI controllers & components (src/ui)", ["src/ui/"], (".rs",), 400, 550),
]


def strip_rust_comments_and_strings(text: str) -> list[str]:
    """Strip comments and string literals while preserving line numbers."""
    out = []
    i = 0
    n = len(text)
    in_block = 0
    in_str = False
    raw_hashes = None
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if in_block > 0:
            if ch == "/" and nxt == "*":
                in_block += 1
                i += 2
            elif ch == "*" and nxt == "/":
                in_block -= 1
                i += 2
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
        elif in_str:
            if ch == "\\" and i + 1 < n:
                if nxt == "\n":
                    out.append("\n")
                i += 2
            elif ch == '"':
                in_str = False
                i += 1
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
        elif raw_hashes is not None:
            if ch == '"':
                end_seq = '"' + ("#" * raw_hashes)
                if text.startswith(end_seq, i):
                    i += len(end_seq)
                    raw_hashes = None
                    continue
            if ch == "\n":
                out.append("\n")
            i += 1
        else:
            if ch == "/" and nxt == "/":
                while i < n and text[i] != "\n":
                    i += 1
            elif ch == "/" and nxt == "*":
                in_block = 1
                i += 2
            elif ch == "r" and (nxt == '"' or nxt == "#"):
                j = i + 1
                while j < n and text[j] == "#":
                    j += 1
                if j < n and text[j] == '"':
                    raw_hashes = j - (i + 1)
                    i = j + 1
                    continue
                out.append(ch)
                i += 1
            elif ch == '"':
                in_str = True
                i += 1
            else:
                out.append(ch)
                i += 1
    return "".join(out).splitlines()


def iter_rs_files(root: str):
    files = []
    if os.path.isfile(root + ".rs"):
        files.append(root + ".rs")
    if os.path.isdir(root):
        for dp, _, fns in os.walk(root):
            for fn in sorted(fns):
                if fn.endswith(".rs"):
                    files.append(os.path.join(dp, fn))
    return files


def check_boundaries() -> list[str]:
    violations = []
    for root, pats in BOUNDARY_RULES:
        compiled = [(lbl, re.compile(p)) for lbl, p in pats]
        for path in iter_rs_files(root):
            with open(path, "r", encoding="utf-8", errors="ignore") as f:
                raw = f.read()
            cleaned = strip_rust_comments_and_strings(raw)
            for idx, line in enumerate(cleaned, 1):
                for lbl, rx in compiled:
                    if rx.search(line):
                        violations.append(f"{path}:{idx}: forbidden import/use of `{lbl}` -> {line.strip()[:80]}")
    # Only explicit transport actions may stop the shared output. An edit
    # publishes a score or a graph, even when it changes the track layout.
    stop_callers = {
        ("src/ui/transport.rs", "toggle_transport"),
        ("src/ui/audio_actions.rs", "apply_mapped_effect"),
        ("src/ui/input.rs", "execute_command"),
        ("src/ui/mcp.rs", "mcp_set_transport"),
        ("src/ui/views/transport.rs", "render_transport_cluster"),
    }
    for path in iter_rs_files("src/ui"):
        with open(path, encoding="utf-8") as f:
            code = "\n".join(strip_rust_comments_and_strings(f.read()))
        for match in re.finditer(r"\.\s*(stop_all|stop_audio|stop_pattern|stop_transport|stop_with_tail)\s*\(|\.\s*player\s*(?:=\s*(?![=])|\.\s*take\s*\()", code):
            method = match.group(1)
            functions = re.findall(r"\bfn\s+(\w+)\s*\(", code[:match.start()])
            owner = (path, functions[-1] if functions else "")
            if method == "stop_transport" and owner in stop_callers:
                continue
            if owner == ("src/ui/audio_actions.rs", "stop_transport") and method in (None, "stop_with_tail"):
                continue
            if method is None and owner in {
                ("src/ui/audio_actions.rs", "finish_playback"),
                ("src/ui/file_playback.rs", "poll_file_playback"),
            }:
                continue
            line = code.count("\n", 0, match.start()) + 1
            violations.append(f"{path}:{line}: only transport may stop or replace playback")
    internal_timeline_rx = re.compile(r"\bother_audio_clips\b")
    for path in iter_rs_files("src/ui"):
        norm = path.replace("\\", "/")
        if norm.startswith("src/ui/timeline/"):
            continue
        with open(path, "r", encoding="utf-8", errors="ignore") as f:
            raw = f.read()
        for idx, line in enumerate(strip_rust_comments_and_strings(raw), 1):
            if internal_timeline_rx.search(line):
                violations.append(
                    f"{path}:{idx}: forbidden direct access to `other_audio_clips` outside `src/ui/timeline/` -> {line.strip()[:80]}"
                )
    return violations


def flatten_keys(obj, prefix=""):
    keys = set()
    if isinstance(obj, dict):
        for k, v in obj.items():
            full = f"{prefix}.{k}" if prefix else k
            if isinstance(v, dict):
                keys |= flatten_keys(v, full)
            else:
                keys.add(full)
    return keys


def check_locales() -> list[str]:
    issues = []
    loc_dir = "assets/locales"
    if not os.path.isdir(loc_dir):
        return issues
    files = sorted(f for f in os.listdir(loc_dir) if f.endswith(".json"))
    if "en.json" not in files:
        return issues
    with open(os.path.join(loc_dir, "en.json"), "r", encoding="utf-8") as f:
        base_keys = flatten_keys(json.load(f))
    for fn in files:
        if fn == "en.json":
            continue
        p = os.path.join(loc_dir, fn)
        try:
            with open(p, "r", encoding="utf-8") as f:
                keys = flatten_keys(json.load(f))
        except Exception as exc:
            issues.append(f"{p}: invalid JSON ({exc})")
            continue
        missing = sorted(base_keys - keys)
        extra = sorted(keys - base_keys)
        if missing:
            issues.append(f"{p}: missing {len(missing)} keys relative to en.json (e.g., {', '.join(missing[:3])})")
        if extra:
            issues.append(f"{p}: {len(extra)} extra keys relative to en.json (e.g., {', '.join(extra[:3])})")
    return issues


def is_test_only_file(path: str) -> bool:
    base = os.path.basename(path)
    return (
        base == "tests.rs"
        or base.endswith("_tests.rs")
        or base.endswith("_test.rs")
        or "/tests/" in path
    )


def count_prod_and_test_lines(path: str) -> tuple[int, int]:
    with open(path, "r", encoding="utf-8", errors="ignore") as f:
        lines = f.readlines()
    if path.endswith(".lua"):
        return len(lines), 0
    for idx, line in enumerate(lines):
        if line.startswith("#[cfg(test)]"):
            return idx, len(lines) - idx
    return len(lines), 0


def classify_file(path: str):
    if is_test_only_file(path):
        return None
    for layer in LAYERS:
        _, _, prefixes, exts, _, _ = layer
        if path.endswith(exts) and any(path.startswith(pre) for pre in prefixes):
            return layer
    return None


def get_changed_files() -> set[str]:
    out = subprocess.check_output(["git", "status", "--porcelain"], text=True)
    changed = set()
    for line in out.splitlines():
        if not line.strip():
            continue
        status = line[:2]
        if "D" in status:
            continue
        raw_path = line[3:].strip()
        if " -> " in raw_path:
            raw_path = raw_path.split(" -> ", 1)[1]
        if os.path.isfile(raw_path):
            changed.add(raw_path)
    return changed


def collect_layer_files(only_changed: set[str] | None):
    buckets = {layer[0]: [] for layer in LAYERS}
    if only_changed is not None:
        candidates = sorted(only_changed)
    else:
        candidates = []
        for root in ("src", "assets/scripts"):
            for dp, _, fns in os.walk(root):
                for fn in sorted(fns):
                    if fn.endswith((".rs", ".lua")):
                        candidates.append(os.path.join(dp, fn))
    for path in candidates:
        layer = classify_file(path)
        if layer is None:
            continue
        prod, tst = count_prod_and_test_lines(path)
        buckets[layer[0]].append((prod, tst, path))
    return buckets


exit_code = 0

violations = check_boundaries()
locale_issues = check_locales()

if violations:
    print("❌ Architectural boundary violations:")
    for v in violations:
        print(f"   - {v}")
    exit_code = 1
else:
    print("✅ Architectural boundaries: 0 violations (musical/primitives/devices/audio/instruments/scripting/explorer/catalog)")

if locale_issues:
    print("❌ Locale parity (assets/locales/*.json):")
    for issue in locale_issues:
        print(f"   - {issue}")
    exit_code = 1
else:
    print("✅ Locale parity: 100% aligned with en.json")

if ONLY_BOUNDARIES:
    sys.exit(exit_code)

print()
changed = get_changed_files() if ONLY_CHANGED else None
buckets = collect_layer_files(changed)

if ONLY_CHANGED:
    print("📏 Per-layer budget on modified files (production lines, excluding #[cfg(test)]):")
    any_over = False
    for lid, name, _, _, ideal, soft_max in LAYERS:
        items = sorted(buckets[lid], reverse=True)
        for prod, tst, path in items:
            tag = "OK" if prod <= ideal else ("WARN" if prod <= soft_max else "OVER")
            if prod > soft_max:
                any_over = True
            if tag != "OK" or SHOW_TOP:
                tst_note = f" (+{tst} test)" if tst else ""
                print(f"   [{tag:6s}] {prod:4d} LOC{tst_note:12s} | cap {soft_max:3d} | {path}")
    if not any_over:
        print("   No modified files exceed their layer's suggested cap.")
else:
    print("📏 Per-layer budget (production lines excluding #[cfg(test)] and *tests.rs):")
    print(f"{'Layer':44s} | {'Files':>5s} | {'Med':>4s} | {'Ideal':>5s} | {'Cap':>4s} | {'>Cap':>5s}")
    print("-" * 83)
    for lid, name, _, _, ideal, soft_max in LAYERS:
        items = sorted(buckets[lid], reverse=True)
        if not items:
            continue
        prods = [p for p, _, _ in items]
        med = prods[len(prods) // 2]
        over = sum(1 for p in prods if p > soft_max)
        print(f"{name:44s} | {len(items):5d} | {med:4d} | ≤{ideal:4d} | {soft_max:4d} | {over:5d}")
    if SHOW_TOP:
        print("\n🔎 Legacy files exceeding the suggested cap (candidates to split when touched):")
        for lid, name, _, _, _, soft_max in LAYERS:
            over_items = [(p, t, path) for p, t, path in sorted(buckets[lid], reverse=True) if p > soft_max]
            if not over_items:
                continue
            print(f"\n  {name} (cap {soft_max} prod LOC):")
            for prod, tst, path in over_items[:6]:
                tst_note = f" (+{tst} test)" if tst else ""
                print(f"    {prod:4d} LOC{tst_note:12s}  {path}")

sys.exit(exit_code)
PY
