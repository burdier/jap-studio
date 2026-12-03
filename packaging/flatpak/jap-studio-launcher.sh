#!/bin/sh
set -eu
export HAY_SFIZZ="/app/lib/libsfizz.so"
export LD_LIBRARY_PATH="/app/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
# In graphical mode, ensure direct access to relative assets/ if cwd is not the app directory;
# in --mcp / --collab mode, preserve the user's working directory.
case "${1:-}" in
  --mcp|--collab)
    exec /app/share/jap-studio/hay-daw "$@"
    ;;
  *)
    cd /app/share/jap-studio
    exec /app/share/jap-studio/hay-daw "$@"
    ;;
esac
