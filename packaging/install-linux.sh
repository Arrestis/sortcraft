#!/bin/sh
# Install SortCraft for the current user (no root required).
set -eu

HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"

install -d "$PREFIX/bin" "$PREFIX/share/applications" "$PREFIX/share/icons/hicolor/256x256/apps"
install -m 0755 "$HERE/sortcraft" "$PREFIX/bin/sortcraft"
install -m 0644 "$HERE/sortcraft.desktop" "$PREFIX/share/applications/sortcraft.desktop"
install -m 0644 "$HERE/sortcraft.png" "$PREFIX/share/icons/hicolor/256x256/apps/sortcraft.png"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
fi

echo "SortCraft installed to $PREFIX/bin/sortcraft"
case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *) echo "Add $PREFIX/bin to your PATH if it is not already there." ;;
esac
