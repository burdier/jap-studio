#!/usr/bin/env bash
# Downloads and extracts the soundfont banks listed in scripts/soundfonts.txt into assets/soundfonts/freepats/.
# Each bank leaves <Name>.sf2 and <Name>.readme.txt (package authorship and license).
# Resumable: skips .sf2 files already present. Requires curl, 7z (p7zip), and tar.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=assets/soundfonts/freepats
CACHE="$OUT/.cache"
mkdir -p "$OUT" "$CACHE"
while read -r url; do
    case "$url" in ''|\#*) continue ;; esac
    archive="$CACHE/$(basename "$url")"
    stem="$(basename "$url" | sed -E 's/-SF2-.*//')"
    if ls "$OUT/$stem"*.sf2 >/dev/null 2>&1; then echo "= $stem (already present)"; continue; fi
    echo "↓ $stem"
    curl -fL --retry 3 -sS -o "$archive" "$url"
    tmp="$(mktemp -d "$CACHE/x.XXXXXX")"
    case "$archive" in
        *.7z) 7z x -y -bso0 -bsp0 -o"$tmp" "$archive" ;;
        *.tar.*) tar -xf "$archive" -C "$tmp" ;;
        *) echo "unknown format: $archive" >&2; rm -rf "$tmp"; continue ;;
    esac
    sf2="$(find "$tmp" -iname '*.sf2' | head -1)"
    if [ -z "$sf2" ]; then echo "  no .sf2 found in $archive" >&2; rm -rf "$tmp"; continue; fi
    mv "$sf2" "$OUT/$(basename "$sf2")"
    readme="$(find "$tmp" -iname 'readme*' | head -1)"
    [ -n "$readme" ] && cp "$readme" "$OUT/$(basename "$sf2" .sf2).readme.txt"
    rm -rf "$tmp" "$archive"
done < scripts/soundfonts.txt
echo "Done: $(ls "$OUT"/*.sf2 | wc -l) banks in $OUT"
