#!/usr/bin/env sh
set -eu

REPO="leleplumi/lelesketch"
APP_NAME="lelesketch"

BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_DIR/applications"
ICON_DIR="$DATA_DIR/icons/hicolor/256x256/apps"
MIME_DIR="$DATA_DIR/mime/packages"

TARGET_BIN="$BIN_DIR/$APP_NAME"
TARGET_DESKTOP="$APP_DIR/$APP_NAME.desktop"
TARGET_ICON="$ICON_DIR/$APP_NAME.png"
TARGET_MIME="$MIME_DIR/$APP_NAME.xml"

uninstall_app() {
    echo "Removing $APP_NAME..."
    rm -f "$TARGET_BIN" "$TARGET_DESKTOP" "$TARGET_ICON" "$TARGET_MIME"
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    if command -v update-mime-database >/dev/null 2>&1; then
        update-mime-database "$DATA_DIR/mime" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f -t "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
    fi
    echo "$APP_NAME uninstalled."
}

if [ "${1:-}" = "--uninstall" ] || [ "${1:-}" = "uninstall" ]; then
    uninstall_app
    exit 0
fi

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
TMP_DIR=""
cleanup() {
    if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
        rm -rf "$TMP_DIR"
    fi
}
trap cleanup EXIT

SRC_BIN=""
SRC_ICON=""

if [ -f "$SCRIPT_DIR/$APP_NAME" ]; then
    SRC_BIN="$SCRIPT_DIR/$APP_NAME"
    if [ -f "$SCRIPT_DIR/icon.png" ]; then
        SRC_ICON="$SCRIPT_DIR/icon.png"
    elif [ -f "$SCRIPT_DIR/$APP_NAME.png" ]; then
        SRC_ICON="$SCRIPT_DIR/$APP_NAME.png"
    fi
else
    TMP_DIR="$(mktemp -d)"
    ARCHIVE_URL="https://github.com/$REPO/releases/latest/download/lelesketch-linux-x86_64.tar.gz"
    echo "Downloading $APP_NAME from $ARCHIVE_URL..."
    if command -v curl >/dev/null 2>&1; then
        curl -fL "$ARCHIVE_URL" -o "$TMP_DIR/lelesketch.tar.gz"
    elif command -v wget >/dev/null 2>&1; then
        wget -O "$TMP_DIR/lelesketch.tar.gz" "$ARCHIVE_URL"
    else
        echo "Error: curl or wget is required to download $APP_NAME." >&2
        exit 1
    fi
    tar -xzf "$TMP_DIR/lelesketch.tar.gz" -C "$TMP_DIR"
    SRC_BIN="$(find "$TMP_DIR" -maxdepth 3 -type f -name "$APP_NAME" | head -n 1)"
    SRC_ICON="$(find "$TMP_DIR" -maxdepth 3 -type f \( -name "icon.png" -o -name "$APP_NAME.png" \) | head -n 1 || true)"
fi

if [ -z "$SRC_BIN" ] || [ ! -f "$SRC_BIN" ]; then
    echo "Error: could not locate '$APP_NAME' binary to install." >&2
    exit 1
fi

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR" "$MIME_DIR"

rm -f "$TARGET_BIN" "$TARGET_BIN.old"
cp "$SRC_BIN" "$TARGET_BIN"
chmod 755 "$TARGET_BIN"

if [ -n "$SRC_ICON" ] && [ -f "$SRC_ICON" ]; then
    cp "$SRC_ICON" "$TARGET_ICON"
fi

cat > "$TARGET_DESKTOP" <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=lelesketch
GenericName=2D Animation Studio
Comment=Lightweight 2D raster frame-by-frame animation and sketching app
Exec=$TARGET_BIN %f
Icon=$APP_NAME
Terminal=false
Categories=Graphics;2DGraphics;RasterGraphics;
MimeType=application/x-lelesketch;
StartupWMClass=lelesketch
EOF
chmod 644 "$TARGET_DESKTOP"

cat > "$TARGET_MIME" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-lelesketch">
    <comment>lelesketch Animation Project</comment>
    <glob pattern="*.lele"/>
  </mime-type>
</mime-info>
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database "$DATA_DIR/mime" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed $APP_NAME to $TARGET_BIN"
echo "Desktop shortcut created at $TARGET_DESKTOP"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Note: add '$BIN_DIR' to your PATH to launch '$APP_NAME' from the terminal." ;;
esac
