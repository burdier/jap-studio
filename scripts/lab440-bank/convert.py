"""python3 -B scripts/lab440-bank/convert.py SOURCE_DIRECTORY OUTPUT_DIRECTORY

Standalone, deterministic conversion to Lab 440 values only. The destination
contains a native preset index (adapted.tsv) and a private audit (report.json).
"""
import argparse
import hashlib
import json
import re
import zipfile
from collections import Counter
from pathlib import Path

from patch import adapt

MAX_BYTES = 64 << 20


def entries(root):
    files = sorted(p for p in root.rglob("*") if p.is_file() and not p.is_symlink())
    for file in files:
        if file.suffix.lower() == ".vital":
            name = str(file.relative_to(root))
            try:
                with file.open("rb") as stream:
                    yield name, stream.read(MAX_BYTES+1)
            except OSError as error:
                yield name, error
    for file in files:
        if file.suffix.lower() != ".vitalbank":
            continue
        name = str(file.relative_to(root))
        try:
            with zipfile.ZipFile(file) as bank:
                for item in sorted(bank.infolist(), key=lambda i: i.filename):
                    if not item.filename.lower().endswith(".vital"):
                        continue
                    label = name + "::" + item.filename
                    try:
                        with bank.open(item) as stream:
                            yield label, stream.read(MAX_BYTES+1)
                    except (OSError, RuntimeError, zipfile.BadZipFile) as error:
                        yield label, error
        except (OSError, zipfile.BadZipFile) as error:
            yield name, error


def clean(text):
    return " ".join(str(text).replace("\x00", "").split())


def category(style, title):
    if style:
        return clean(style)
    for kind, pattern in [("Bass", "bass|sub|808|bs"), ("Keys", "keys?|piano|pluck|pl|ky|bell"),
                          ("Lead", "lead|ld"), ("Pad", "pad|pd|strings?"), ("Sequence", "seq|arp"),
                          ("Percussion", "kick|snare|hat|drum"), ("SFX", "fx|riser|impact")]:
        if re.search(r"\b(" + pattern + r")\b", title.replace("_", " "), re.I):
            return kind
    return "Other"


def convert(root, out):
    seen, names, states = {}, set(), {}
    audit, rows = [], []
    for path, blob in entries(root):
        item = {"source": path}
        audit.append(item)
        try:
            if isinstance(blob, Exception):
                raise ValueError(str(blob))
            if len(blob) > MAX_BYTES:
                raise ValueError("preset exceeds 64 MiB")
            raw = blob.rstrip(b"\0")
            key = hashlib.sha256(raw).hexdigest()
            if key in seen:
                item.update(status="duplicate", name=seen[key])
                continue
            data = json.loads(raw)
            patch, info = adapt(data)
            title = clean(data.get("preset_name") or "") or clean(Path(path).stem)
            if title.lower() in ("init", "init preset", "default"):
                title = clean(Path(path).stem)
            name = title
            n = 1
            while name.casefold() in names:
                n += 1
                name = f"{title} ({n})"
            kind = category(data.get("preset_style"), title)
            values = " ".join(f"{i}={x:.9g}" for i, x in sorted(patch.items()))
            if values in states:
                item["same_settings_as"] = states[values]
            states.setdefault(values, name)
            names.add(name.casefold())
            rows.append((name, kind, values))
            seen[key] = name
            item.update(status="adapted", name=name, category=kind, **info)
        except (ValueError, KeyError, TypeError, IndexError, OverflowError, AttributeError,
                ZeroDivisionError, RecursionError) as error:
            item.update(status="failed", reason=str(error))
    if not audit:
        raise SystemExit("No .vital or .vitalbank found.")
    stats = Counter(i["status"] for i in audit)
    stats.update(total=len(audit), distinct_settings=len(states))
    print(dict(stats))
    out.mkdir(parents=True, exist_ok=True)
    (out/"report.json").write_text(json.dumps({"summary": stats, "presets": audit},
                                              ensure_ascii=False, indent=2), encoding="utf-8")
    if rows:
        tmp = out/"adapted.tmp"
        tmp.write_text("".join("\t".join(r)+"\n" for r in sorted(rows, key=lambda x: x[0].casefold())),
                       encoding="utf-8")
        tmp.replace(out/"adapted.tsv")
    return int(bool(stats["failed"]))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    raise SystemExit(convert(args.source, args.output))
