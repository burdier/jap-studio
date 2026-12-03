#!/usr/bin/env bash
# Generate cargo-sources.json from Cargo.lock
# Required so Flatpak can download all Rust dependencies before entering the offline sandbox.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

echo "==> Checking dependencies for Flatpak Cargo Generator..."

if [ ! -f "$PROJECT_ROOT/Cargo.lock" ]; then
    echo "Error: Cargo.lock not found in $PROJECT_ROOT" >&2
    exit 1
fi

VENV_DIR="$SCRIPT_DIR/.generator-venv"

if ! python3 -c "import aiohttp" 2>/dev/null; then
    echo "==> Creating isolated virtual environment for packaging tools..."
    python3 -m venv "$VENV_DIR"
    "$VENV_DIR/bin/pip" install --quiet --upgrade pip
    "$VENV_DIR/bin/pip" install --quiet aiohttp tomlkit
    PYTHON_EXEC="$VENV_DIR/bin/python3"
else
    PYTHON_EXEC="python3"
fi

echo "==> Generating $SCRIPT_DIR/cargo-sources.json from Cargo.lock..."
"$PYTHON_EXEC" "$SCRIPT_DIR/flatpak-cargo-generator.py" \
    "$PROJECT_ROOT/Cargo.lock" \
    -o "$SCRIPT_DIR/cargo-sources.json"

echo "==> Done! cargo-sources.json generated successfully."
