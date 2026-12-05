#!/bin/bash
set -e

log()  { echo "[gen_icon] $*"; }
warn() { echo "[gen_icon] WARNING: $*" >&2; }
err()  { echo "[gen_icon] ERROR: $*" >&2; exit 1; }

usage() {
    cat <<'EOF'
Usage: ./gen_icon.sh <android_xxxxhdpi_dir> [convert_path] [icnsify_path]

Run from the res/ directory.

Tool lookup order for each executable: PATH -> environment -> argument.
  ImageMagick : PATH(magick|convert) -> $IM_CONVERT_PATH -> arg2
  icnsify     : PATH(icnsify)        -> $ICNSIFY_PATH   -> arg3
EOF
}

ANDROID_SRC="${1:-}"
CONVERT_ARG="${2:-}"
ICNSIFY_ARG="${3:-}"

if [ $# -eq 0 ]; then
    usage
    exit 1
fi

is_imagemagick() {
    "$1" -version 2>/dev/null | head -n 1 | grep -qi imagemagick
}

find_imagemagick() {
    local name path cand
    for name in magick convert; do
        path=$(command -v "$name" 2>/dev/null) || true
        [ -n "$path" ] || continue
        if is_imagemagick "$path"; then
            echo "$path"
            return 0
        fi
        warn "ignoring '$path' from PATH: not ImageMagick"
    done
    for cand in "${IM_CONVERT_PATH:-}" "$CONVERT_ARG"; do
        [ -n "$cand" ] && [ -f "$cand" ] || continue
        if is_imagemagick "$cand"; then
            echo "$cand"
            return 0
        fi
        warn "ignoring '$cand': not ImageMagick"
    done
    return 1
}

find_icnsify() {
    local path cand
    path=$(command -v icnsify 2>/dev/null) || true
    if [ -n "$path" ]; then
        echo "$path"
        return 0
    fi
    for cand in "${ICNSIFY_PATH:-}" "$ICNSIFY_ARG"; do
        if [ -n "$cand" ] && [ -f "$cand" ]; then
            echo "$cand"
            return 0
        fi
    done
    return 1
}

CONVERT=$(find_imagemagick) || err "ImageMagick not found in PATH, \$IM_CONVERT_PATH or arg2"
log "ImageMagick: $CONVERT"

ICNSIFY=$(find_icnsify) || err "icnsify not found in PATH, \$ICNSIFY_PATH or arg3"
log "icnsify: $ICNSIFY"

# --- Android ---
if [ -z "$ANDROID_SRC" ]; then
    warn "no android source dir given, skipping Android icons"
else
    [ -d "$ANDROID_SRC" ] || err "Android source directory not found: $ANDROID_SRC"
    log "Processing Android icons from: $ANDROID_SRC"

    # Android densities and their multipliers (relative to mdpi=1x)
    # Source icons are at 12x scale, so we divide by 12 then multiply by density
    declare -A DENSITIES=(
        ["mdpi"]=1
        ["hdpi"]=1.5
        ["xhdpi"]=2
        ["xxhdpi"]=3
        ["xxxhdpi"]=4
    )

    ICON_TYPES=(
        "ic_launcher.png"
        "ic_launcher_foreground.png"
        "ic_launcher_round.png"
        "ic_stat_logo.png"
    )

    TARGET_DIR="../flutter/android/app/src/main/res"

    for icon_type in "${ICON_TYPES[@]}"; do
        source_file="$ANDROID_SRC/$icon_type"

        if [ ! -f "$source_file" ]; then
            warn "source icon not found, skipping: $source_file"
            continue
        fi

        log "Processing: $icon_type"

        dimensions=$("$CONVERT" "$source_file" -ping -format "%w %h" info:)
        source_width=$(echo $dimensions | awk '{print $1}')
        source_height=$(echo $dimensions | awk '{print $2}')
        log "  source size: ${source_width}x${source_height}"

        for density in "${!DENSITIES[@]}"; do
            target_dir="$TARGET_DIR/mipmap-$density"
            mkdir -p "$target_dir"

            # Calculate target size: source_size / 12 * multiplier
            target_width=$(awk "BEGIN {printf \"%.0f\", $source_width / 12 * ${DENSITIES[$density]}}")
            target_height=$(awk "BEGIN {printf \"%.0f\", $source_height / 12 * ${DENSITIES[$density]}}")

            "$CONVERT" "$source_file" -resize "${target_width}x${target_height}" "$target_dir/$icon_type"
            log "  -> $target_dir/$icon_type (${target_width}x${target_height})"
        done
    done

    log "Android icons processing complete."
fi

# --- res/icon.ico ---
[ -f icon.png ] || err "icon.png not found in current directory"
log "Processing res/icon.ico from icon.png"

for size in 16 32 48 64 128 256 512 1024; do
    "$CONVERT" icon.png -resize ${size}x${size} PNG32:${size}.png
done
"$CONVERT" 16.png 32.png 48.png 64.png 128.png 256.png icon.ico
log "  -> icon.ico"

# --- Linux hicolor ---
log "Processing Linux hicolor icons from icon.png"

LINUX_ICONS=(
    "32x32.png 32"
    "64x64.png 64"
    "128x128.png 128"
    "128x128@2x.png 256"
)

for entry in "${LINUX_ICONS[@]}"; do
    read -r name px <<< "$entry"
    "$CONVERT" icon.png -resize ${px}x${px} "$name"
    log "  -> $name (${px}x${px})"
done

# --- macOS icns ---
[ -f mac-icon.png ] || err "mac-icon.png not found in current directory"
log "Processing macOS AppIcon.icns from mac-icon.png"

"$ICNSIFY" -i mac-icon.png -o ../flutter/macos/Runner/AppIcon.icns
log "  -> ../flutter/macos/Runner/AppIcon.icns"

# --- iOS ---
IOS_DIR="../flutter/ios/Runner/Assets.xcassets/AppIcon.appiconset"
IOS_SRC="$IOS_DIR/Icon-App-1024x1024@1x.png"
[ -f "$IOS_SRC" ] || err "iOS source icon not found: $IOS_SRC"
log "Processing iOS icons from $IOS_SRC"

IOS_ICONS=(
    "Icon-App-20x20@1x.png 20"
    "Icon-App-20x20@2x.png 40"
    "Icon-App-20x20@3x.png 60"
    "Icon-App-29x29@1x.png 29"
    "Icon-App-29x29@2x.png 58"
    "Icon-App-29x29@3x.png 87"
    "Icon-App-40x40@1x.png 40"
    "Icon-App-40x40@2x.png 80"
    "Icon-App-40x40@3x.png 120"
    "Icon-App-60x60@2x.png 120"
    "Icon-App-60x60@3x.png 180"
    "Icon-App-76x76@1x.png 76"
    "Icon-App-76x76@2x.png 152"
    "Icon-App-83.5x83.5@2x.png 167"
    "Icon-App-1024x1024@1x.png 1024"
)

for entry in "${IOS_ICONS[@]}"; do
    read -r name px <<< "$entry"
    "$CONVERT" "$IOS_SRC" -resize ${px}x${px} -alpha remove "$IOS_DIR/$name"
    log "  -> $IOS_DIR/$name (${px}x${px})"
done

log "All icons processing complete."
