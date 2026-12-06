#!/usr/bin/env bash
# Builds Viper Music's release packages. On Linux, `appimage` writes Viper-Music-x86_64.AppImage and
# `install` builds the AppImage and installs it as $PREFIX/bin/viper (default ~/.local) with its icon
# and a launcher. On macOS, `macos` writes a universal app as a zip and a disk image. On Windows (Git
# Bash), `windows` writes the standalone .exe and, with Inno Setup, an installer. Every package
# updates itself in place from the GitHub releases.
#
# Usage: scripts/build.sh appimage | install | macos | windows
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

die() {
  echo "$*" >&2
  exit 1
}

usage() {
  cat <<'EOF'
Usage: scripts/build.sh appimage | install | macos | windows

  appimage  Build target/appimage/Viper-Music-x86_64.AppImage
  install   Build the AppImage and install it under $PREFIX (default ~/.local): bin/viper,
            the icon, and share/applications/viper.desktop
  macos     Build target/macos/Viper-Music-macOS.zip and Viper-Music-macOS.dmg, holding a
            universal (Apple silicon and Intel) Viper Music.app
  windows   Build target/windows/Viper-Music-x86_64.exe and, when Inno Setup is installed,
            target/windows/Viper-Music-Setup-x86_64.exe
EOF
}

# The launcher's name matches the app id the window reports, so the desktop shows its icon.
app_id="viper"
version="$(awk -F '"' '/^version = / { print $2; exit }' Cargo.toml)"

require_tools() {
  local tool
  for tool in "$@"; do
    command -v "$tool" > /dev/null || die "$tool is required."
  done
}

build_appimage() {
  require_tools cargo curl
  [[ "$(uname -m)" == x86_64 ]] || die "AppImage packaging supports x86_64; detected $(uname -m)."

  local tools_dir="${XDG_CACHE_HOME:-$HOME/.cache}/viper/appimage-tools"
  local linuxdeploy="$tools_dir/linuxdeploy-x86_64.AppImage"
  local appimage_dir="$repo_root/target/appimage"
  local appdir="$appimage_dir/AppDir"
  local out="$appimage_dir/Viper-Music-x86_64.AppImage"
  local appimage_desktop="$appimage_dir/viper.desktop"

  mkdir -p "$tools_dir" "$appimage_dir"
  if [[ ! -x "$linuxdeploy" ]]; then
    curl --fail --location --retry 3 \
      https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage \
      --output "$linuxdeploy"
    chmod +x "$linuxdeploy"
  fi

  cargo build --profile dist
  rm -rf "$appdir"
  # linuxdeploy matches the desktop file's Icon= name against the icon file name.
  sed 's|^Icon=.*|Icon=logo|' packaging/viper.desktop > "$appimage_desktop"

  (
    cd "$appimage_dir"
    LDAI_OUTPUT="$out" LDAI_VERSION="$version" APPIMAGE_EXTRACT_AND_RUN=1 "$linuxdeploy" \
      --appdir "$appdir" \
      --executable "$repo_root/target/dist/viper" \
      --desktop-file "$appimage_desktop" \
      --icon-file "$repo_root/assets/logo.png" \
      --output appimage
  )
  [[ -f "$out" ]] || die "Expected $out after the build."
  echo "AppImage: $out"
}

install_app() {
  local prefix="${PREFIX:-$HOME/.local}"
  local bin_path="$prefix/bin/viper"
  local apps_dir="$prefix/share/applications"
  local icons_dir="$prefix/share/icons/hicolor"
  local launcher="$apps_dir/$app_id.desktop"

  build_appimage
  # Moved into place rather than written over, so a running Viper Music keeps its file and the new
  # version starts the next time it opens. This also replaces an earlier install's bare binary.
  install -Dm755 target/appimage/Viper-Music-x86_64.AppImage "$bin_path.new"
  mv -f "$bin_path.new" "$bin_path"
  echo "AppImage: $bin_path"

  install -Dm644 assets/logo.png "$icons_dir/512x512/apps/$app_id.png"
  # Earlier installs wrote smaller sizes of the icon. The shell picks one of those for notifications,
  # so remove them and let the theme scale the 512px copy.
  find "$icons_dir" -path "*/apps/$app_id.png" ! -path "$icons_dir/512x512/apps/$app_id.png" -delete
  echo "Icon: $icons_dir/512x512/apps/$app_id.png"

  # The launcher's Exec is the absolute binary path, so it goes stale when the prefix or the
  # desktop file changes. Compare the rendered launcher with the installed copy before rewriting it.
  local rendered
  rendered="$(sed "s|^Exec=.*|Exec=$bin_path|" packaging/viper.desktop)"
  # HACK: see install_launcher_icon in src/shared/logo.rs. The app points the launcher at the icon
  # of the chosen logo, so keep that choice.
  local chosen_icon
  chosen_icon="$(sed -n 's/^Icon=\(viper-logo-.*\)$/\1/p' "$launcher" 2> /dev/null || true)"
  if [[ -n "$chosen_icon" && -f "$icons_dir/512x512/apps/$chosen_icon.png" ]]; then
    rendered="$(sed "s|^Icon=.*|Icon=$chosen_icon|" <<< "$rendered")"
  fi
  mkdir -p "$apps_dir"
  if [[ ! -f "$launcher" ]]; then
    echo "Launcher: new install, writing $launcher"
  elif [[ "$rendered" == "$(cat "$launcher")" ]]; then
    echo "Launcher: up to date"
  else
    echo "Launcher: stale, rewriting $launcher"
  fi
  printf '%s\n' "$rendered" > "$launcher"
  if command -v desktop-file-validate > /dev/null; then
    desktop-file-validate "$launcher"
  fi

  refresh_caches "$apps_dir" "$icons_dir"

  case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *) echo "Note: $prefix/bin is not on PATH, so the 'viper' command won't resolve." ;;
  esac
  echo "Installed Viper Music $version. Open it from the application menu."
}

refresh_caches() {
  local apps_dir="$1" icons_dir="$2"
  if command -v update-desktop-database > /dev/null; then
    update-desktop-database -q "$apps_dir"
  fi
  if command -v gtk-update-icon-cache > /dev/null && [[ -f "$icons_dir/index.theme" ]]; then
    gtk-update-icon-cache -q -t -f "$icons_dir"
  fi
  # Plasma 6 keeps its own application cache, which is what the KDE menu reads.
  if command -v kbuildsycoca6 > /dev/null; then
    kbuildsycoca6 --noincremental > /dev/null 2>&1 \
      || echo "Warning: kbuildsycoca6 failed; the KDE menu may update after you log in again."
  fi
}

# Builds a universal Viper Music.app, signs it ad hoc so it runs on Apple silicon, and packs it as
# the zip the app updates itself from and a disk image for first installs.
build_macos() {
  require_tools cargo lipo codesign ditto hdiutil iconutil sips
  [[ "$(uname -s)" == Darwin ]] || die "macOS packages build on macOS."

  local out_dir="$repo_root/target/macos"
  local app="$out_dir/Viper Music.app"
  local targets=(aarch64-apple-darwin x86_64-apple-darwin)
  local target binaries=() target_args=()
  for target in "${targets[@]}"; do
    if command -v rustup > /dev/null; then
      rustup target add "$target" > /dev/null
    fi
    target_args+=(--target "$target")
    binaries+=("target/$target/dist/viper")
  done
  # One cargo run builds both halves at once. Only release packages update themselves; see
  # src/platform/package.rs.
  VIPER_SELF_UPDATE=1 cargo build --profile dist "${target_args[@]}"

  rm -rf "$out_dir"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  lipo -create -output "$app/Contents/MacOS/viper" "${binaries[@]}"
  sed "s|@VERSION@|$version|g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
  make_icns "$app/Contents/Resources/viper.icns"
  codesign --force --sign - --timestamp=none "$app"

  # ditto keeps the bundle's permissions and signature, which zip does not.
  ditto -c -k --keepParent "$app" "$out_dir/Viper-Music-macOS.zip"
  local staging="$out_dir/dmg"
  mkdir -p "$staging"
  cp -R "$app" "$staging/"
  ln -s /Applications "$staging/Applications"
  hdiutil create -quiet -volname "Viper Music" -srcfolder "$staging" -ov -format UDZO \
    "$out_dir/Viper-Music-macOS.dmg"
  rm -rf "$staging"
  echo "App: $out_dir/Viper-Music-macOS.zip"
  echo "Disk image: $out_dir/Viper-Music-macOS.dmg"
}

# Writes the app icon in every size macOS asks for, from the 512 px logo.
make_icns() {
  local icns="$1"
  local iconset
  iconset="$(mktemp -d)/viper.iconset"
  mkdir -p "$iconset"
  local size
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/logo.png --out "$iconset/icon_${size}x${size}.png" > /dev/null
    if ((size < 512)); then
      sips -z $((size * 2)) $((size * 2)) assets/logo.png \
        --out "$iconset/icon_${size}x${size}@2x.png" > /dev/null
    fi
  done
  iconutil -c icns "$iconset" -o "$icns"
  rm -rf "$(dirname "$iconset")"
}

# Builds the standalone .exe the app updates itself from, and the installer when Inno Setup's
# compiler is available.
build_windows() {
  require_tools cargo
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) ;;
    *) die "Windows packages build on Windows, from Git Bash." ;;
  esac

  local out_dir="$repo_root/target/windows"
  local exe="$out_dir/Viper-Music-x86_64.exe"
  # Only release packages update themselves; see src/platform/package.rs.
  VIPER_SELF_UPDATE=1 cargo build --profile dist
  rm -rf "$out_dir"
  mkdir -p "$out_dir"
  cp target/dist/viper.exe "$exe"
  echo "Executable: $exe"

  local iscc
  iscc="$(command -v iscc || command -v ISCC.exe || true)"
  if [[ -z "$iscc" && -x "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" ]]; then
    iscc="/c/Program Files (x86)/Inno Setup 6/ISCC.exe"
  fi
  if [[ -z "$iscc" ]]; then
    echo "Inno Setup is not installed, so no installer was built."
    return
  fi
  "$iscc" -Q "-DVersion=$version" "-DSource=$(cygpath -w "$exe")" "-O$(cygpath -w "$out_dir")" \
    packaging/windows/viper.iss
  echo "Installer: $out_dir/Viper-Music-Setup-x86_64.exe"
}

case "${1:-}" in
  appimage) build_appimage ;;
  install) install_app ;;
  macos) build_macos ;;
  windows) build_windows ;;
  -h | --help) usage ;;
  *)
    usage >&2
    exit 1
    ;;
esac
