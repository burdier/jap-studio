#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
if flatpak info com.google.Chrome >/dev/null 2>&1; then
  CHROME_CMD=(flatpak run "--filesystem=$ROOT_DIR:ro" "--filesystem=/tmp:rw" com.google.Chrome)
elif command -v google-chrome >/dev/null 2>&1; then
  CHROME_CMD=(google-chrome)
elif command -v chromium >/dev/null 2>&1; then
  CHROME_CMD=(chromium)
else
  echo "Error: Google Chrome or Chromium is required to generate the PDF." >&2
  exit 1
fi

# Keep browser bookmarks, chapter links and selectable notation labels intact.
stage="$(mktemp -d /tmp/jap-manual.XXXXXXXX)"
trap 'rm -f "$stage/manual.pdf" "$stage/manual-es.pdf"; rmdir "$stage"' EXIT
for suffix in "" "-es"; do
  src="$ROOT_DIR/docs/manual/manual$suffix.html"
  raw="$stage/manual$suffix.pdf"
  out="$ROOT_DIR/landing/manual-jap-studio$suffix.pdf"
  echo "Generating $out"
  "${CHROME_CMD[@]}" --headless=new --disable-gpu --no-pdf-header-footer \
    --print-to-pdf="$raw" "file://$src"
  test -s "$raw"
  if command -v pdfinfo >/dev/null 2>&1; then
    pages="$(LC_ALL=C pdfinfo "$raw" | awk '/^Pages:/ {print $2}')"
    if [[ "$pages" != 21 ]]; then
      echo "Unexpected page count ($pages). Check the chapter index before publishing." >&2
      exit 1
    fi
  fi
done
for suffix in "" "-es"; do
  mv "$stage/manual$suffix.pdf" "$ROOT_DIR/landing/manual-jap-studio$suffix.pdf"
done
