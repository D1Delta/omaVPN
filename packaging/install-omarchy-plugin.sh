#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="/home/pepe/Projects/omavpn"
PLUGIN_DST="$HOME/.config/omarchy/plugins/omavpn"
SHELL_JSON="$HOME/.config/omarchy/shell.json"
BINDINGS_LUA="$HOME/.config/hypr/bindings.lua"

mkdir -p "$PLUGIN_DST"
cp -f "$PROJECT_DIR/packaging/omarchy-plugin/manifest.json" "$PLUGIN_DST/manifest.json"
cp -f "$PROJECT_DIR/packaging/omarchy-plugin/OmaVpn.qml" "$PLUGIN_DST/OmaVpn.qml"

# Enable {"id": "omavpn"} in ~/.config/omarchy/shell.json
if [ -f "$SHELL_JSON" ]; then
    jq '.plugins = ([.plugins[]? | select(type == "object" and .id != "omavpn")] + [{"id": "omavpn"}])' "$SHELL_JSON" > "${SHELL_JSON}.tmp"
    mv "${SHELL_JSON}.tmp" "$SHELL_JSON"
fi

# Add SUPER + ALT + O keybinding to ~/.config/hypr/bindings.lua
if [ -f "$BINDINGS_LUA" ]; then
    if ! grep -q "omarchy-shell shell toggle omavpn" "$BINDINGS_LUA"; then
        printf '\n-- omaVPN overlay (Super + Alt + O)\no.bind("SUPER + ALT + O", "omaVPN", "omarchy-shell shell toggle omavpn")\n' >> "$BINDINGS_LUA"
    fi
fi

export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="wayland-1"
export OMARCHY_PATH="/usr/share/omarchy"

# Reload Hyprland config so SUPER + ALT + O is active immediately
omarchy-restart-hyprctl >/dev/null 2>&1 || hyprctl reload >/dev/null 2>&1 || true

# Give inotifywait/FileView 400ms to pick up the new plugin & shell.json
sleep 0.5
omarchy-shell shell listPlugins || true
