#!/usr/bin/env bash
# Rebuild fixture ELF packages (requires system gcc; clears AppImage LD_LIBRARY_PATH).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
CLEAN_ENV=(env -u LD_LIBRARY_PATH -u APPDIR -u APPIMAGE -u QT_PLUGIN_PATH PATH=/usr/bin:/usr/local/bin)
GCC=(/usr/bin/gcc)

mkdir -p "$ROOT/libb-1.0.0/lib" "$ROOT/liba-1.0.0/lib" "$ROOT/app-1.0.0/bin"

"${CLEAN_ENV[@]}" "${GCC[@]}" -shared -fPIC -Wl,-soname,libb.so \
  -o "$ROOT/libb-1.0.0/lib/libb.so" "$ROOT/libb-1.0.0/lib/libb.c"

"${CLEAN_ENV[@]}" "${GCC[@]}" -shared -fPIC -Wl,-soname,liba.so \
  -L"$ROOT/libb-1.0.0/lib" -lb -Wl,-rpath-link,"$ROOT/libb-1.0.0/lib" \
  -o "$ROOT/liba-1.0.0/lib/liba.so" "$ROOT/liba-1.0.0/lib/liba.c"

"${CLEAN_ENV[@]}" "${GCC[@]}" \
  -L"$ROOT/liba-1.0.0/lib" -L"$ROOT/libb-1.0.0/lib" \
  -Wl,-rpath-link,"$ROOT/liba-1.0.0/lib" -Wl,-rpath-link,"$ROOT/libb-1.0.0/lib" \
  -o "$ROOT/app-1.0.0/bin/app" "$ROOT/app-1.0.0/bin/app.c" -la -lb

echo "fixtures rebuilt"
