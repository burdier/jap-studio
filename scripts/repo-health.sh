#!/usr/bin/env bash
# Diagnóstico rápido de salud del repositorio: fronteras arquitectónicas,
# presupuestos de tamaño por capa (descontando tests) y paridad de idiomas.
#
# Uso:
#   bash scripts/repo-health.sh               # reporte completo (fronteras + presupuestos + locales)
#   bash scripts/repo-health.sh --top         # incluye lista de archivos prioritarios para dividir
#   bash scripts/repo-health.sh --changed     # evalúa solo archivos tocados en git status/diff
#   bash scripts/repo-health.sh --boundaries  # solo fronteras y paridad i18n (rápido para CI/check.sh)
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

# Reglas estrictas de frontera: (ruta_base, lista de (etiqueta, regex sobre código sin strings/comentarios))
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

# Presupuesto de líneas de producción (sin contar #[cfg(test)] ni *tests.rs) por capa:
# (id, nombre_legible, prefijos, extensiones, objetivo_max, tope_dividir)
LAYERS = [
    ("lua-core", "Scripts Lua (FX / MIDI / Pistas / Hilos)", ["assets/scripts/components/", "assets/scripts/midi/", "assets/scripts/tracks/", "assets/scripts/hilos/"], (".lua",), 80, 150),
    ("lua-tools", "Herramientas Lua interactivas", ["assets/scripts/tools/"], (".lua",), 200, 320),
    ("audio-rt", "Motor de audio RT (src/audio)", ["src/audio/", "src/audio.rs"], (".rs",), 300, 450),
    ("instruments", "Estado de instrumentos (src/instruments)", ["src/instruments/", "src/instruments.rs"], (".rs",), 300, 450),
    ("primitives", "Primitivos DSP (src/primitives)", ["src/primitives/", "src/primitives.rs", "src/component.rs"], (".rs",), 400, 550),
    ("devices", "Dispositivos DSP (src/devices)", ["src/devices/", "src/devices.rs"], (".rs",), 400, 550),
    ("musical", "Dominio musical headless (src/musical)", ["src/musical/", "src/musical.rs"], (".rs",), 350, 450),
    ("project", "Persistencia CRDT y P2P (project/collab)", ["src/project/", "src/project.rs", "src/collaboration/"], (".rs",), 350, 450),
    ("host-core", "Scripting Rust, Explorer y Catálogo", ["src/scripting/", "src/scripting.rs", "src/explorer/", "src/catalog/", "src/catalog.rs", "src/actions/", "src/actions.rs", "src/paths.rs", "src/mcp.rs"], (".rs",), 250, 350),
    ("ui-views", "Vistas declarativas GPUI (src/ui/views)", ["src/ui/views/"], (".rs",), 500, 700),
    ("ui-ctrl", "Controladores y componentes UI (src/ui)", ["src/ui/"], (".rs",), 400, 550),
]


def strip_rust_comments_and_strings(text: str) -> list[str]:
    """Elimina comentarios y cadenas literales preservando el número de línea."""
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
                        violations.append(f"{path}:{idx}: import/uso prohibido de `{lbl}` -> {line.strip()[:80]}")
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
                    f"{path}:{idx}: acceso directo prohibido a `other_audio_clips` fuera de `src/ui/timeline/` -> {line.strip()[:80]}"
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
    if "es.json" not in files:
        return issues
    with open(os.path.join(loc_dir, "es.json"), "r", encoding="utf-8") as f:
        base_keys = flatten_keys(json.load(f))
    for fn in files:
        if fn == "es.json":
            continue
        p = os.path.join(loc_dir, fn)
        try:
            with open(p, "r", encoding="utf-8") as f:
                keys = flatten_keys(json.load(f))
        except Exception as exc:
            issues.append(f"{p}: JSON inválido ({exc})")
            continue
        missing = sorted(base_keys - keys)
        extra = sorted(keys - base_keys)
        if missing:
            issues.append(f"{p}: faltan {len(missing)} claves respecto a es.json (ej. {', '.join(missing[:3])})")
        if extra:
            issues.append(f"{p}: sobran {len(extra)} claves respecto a es.json (ej. {', '.join(extra[:3])})")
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
    print("❌ Fronteras arquitectónicas rotas:")
    for v in violations:
        print(f"   - {v}")
    exit_code = 1
else:
    print("✅ Fronteras arquitectónicas: 0 violaciones (musical/primitives/devices/audio/instruments/scripting/explorer/catalog)")

if locale_issues:
    print("❌ Paridad de idiomas (assets/locales/*.json):")
    for issue in locale_issues:
        print(f"   - {issue}")
    exit_code = 1
else:
    print("✅ Paridad de idiomas: 100% alineados con es.json")

if ONLY_BOUNDARIES:
    sys.exit(exit_code)

print()
changed = get_changed_files() if ONLY_CHANGED else None
buckets = collect_layer_files(changed)

if ONLY_CHANGED:
    print("📏 Presupuesto por capa en archivos modificados (líneas de producción, excluyendo #[cfg(test)]):")
    any_over = False
    for lid, name, _, _, ideal, soft_max in LAYERS:
        items = sorted(buckets[lid], reverse=True)
        for prod, tst, path in items:
            tag = "OK" if prod <= ideal else ("AVISO" if prod <= soft_max else "EXCEDE")
            if prod > soft_max:
                any_over = True
            if tag != "OK" or SHOW_TOP:
                tst_note = f" (+{tst} test)" if tst else ""
                print(f"   [{tag:6s}] {prod:4d} LOC{tst_note:12s} | tope {soft_max:3d} | {path}")
    if not any_over:
        print("   Ningún archivo modificado supera el tope sugerido de su capa.")
else:
    print("📏 Presupuesto por capa (líneas de producción sin #[cfg(test)] ni *tests.rs):")
    print(f"{'Capa':44s} | {'Arch':>4s} | {'Med':>4s} | {'Ideal':>5s} | {'Tope':>4s} | {'>Tope':>5s}")
    print("-" * 82)
    for lid, name, _, _, ideal, soft_max in LAYERS:
        items = sorted(buckets[lid], reverse=True)
        if not items:
            continue
        prods = [p for p, _, _ in items]
        med = prods[len(prods) // 2]
        over = sum(1 for p in prods if p > soft_max)
        print(f"{name:44s} | {len(items):4d} | {med:4d} | ≤{ideal:4d} | {soft_max:4d} | {over:5d}")
    if SHOW_TOP:
        print("\n🔎 Archivos heredados que superan el tope sugerido (candidatos a dividir al tocarlos):")
        for lid, name, _, _, _, soft_max in LAYERS:
            over_items = [(p, t, path) for p, t, path in sorted(buckets[lid], reverse=True) if p > soft_max]
            if not over_items:
                continue
            print(f"\n  {name} (tope {soft_max} LOC prod):")
            for prod, tst, path in over_items[:6]:
                tst_note = f" (+{tst} test)" if tst else ""
                print(f"    {prod:4d} LOC{tst_note:12s}  {path}")

sys.exit(exit_code)
PY
