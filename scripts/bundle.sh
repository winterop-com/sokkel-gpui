#!/usr/bin/env bash
# Builds the example apps in release and puts each in dist/apps: a macOS .app with its icon and an
# ad-hoc signature, which is good for the Mac it was built on, or a plain binary elsewhere. The licenses
# that must go with it are in the app's Resources, or in dist/apps/licenses.
# Usage: scripts/bundle.sh [app ...]   (every program in examples/ when none is named)
set -euo pipefail
cd "$(dirname "$0")/.."

names=("$@")
if [ "$#" -eq 0 ]; then
  while IFS= read -r name; do names+=("$name"); done < <(
    cargo metadata --no-deps --format-version 1 | jq -r --arg root "$PWD/examples/" '
      .packages[] | select(.manifest_path | startswith($root))
      | select(any(.targets[]; .kind | index("bin"))) | .name' | sort
  )
fi

# What the licenses of the code, fonts and data inside a program ask to go with it: licenses_for <app> <folder>
licenses_for() {
  local file
  rm -rf "$2"
  { echo LICENSE; echo THIRD_PARTY_NOTICES.md
    find crates "examples/$1" -type f \( -iname 'license*' -o -iname 'notice*' -o -iname '*-ofl.txt' \) -not -name '*.rs' -not -name '*.png'
  } | while IFS= read -r file; do
    mkdir -p "$2/$(dirname "$file")"
    cp "$file" "$2/$file"
  done
}

cargo build --release "${names[@]/#/-p}"

version=$(awk -F'"' '/^version/ { print $2; exit }' Cargo.toml)
built="${CARGO_TARGET_DIR:-target}/release"
mkdir -p dist/apps
for name in "${names[@]}"; do
  if [ "$(uname)" != "Darwin" ]; then
    cp "$built/$name" "dist/apps/$name"
    licenses_for "$name" "dist/apps/licenses/$name"
    echo "dist/apps/$name"
    continue
  fi
  # as its menus call it: the name in its manifest, or its own, where scene-editor is "Scene editor"
  title=$(cargo metadata --no-deps --format-version 1 | jq -r --arg name "$name" '
    .packages[] | select(.name == $name) | .metadata.bundle.name // empty')
  : "${title:="$(tr '[:lower:]' '[:upper:]' <<< "${name:0:1}")$(tr '-' ' ' <<< "${name:1}")"}"
  app="dist/apps/$title.app"
  rm -rf "$app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$built/$name" "$app/Contents/MacOS/$name"
  licenses_for "$name" "$app/Contents/Resources/Licenses"
  uv run -q scripts/icon.py "$title" "$app/Contents/Resources/AppIcon.icns"
  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$title</string>
  <key>CFBundleDisplayName</key><string>$title</string>
  <key>CFBundleIdentifier</key><string>dev.sokkel-gpui.$name</string>
  <key>CFBundleExecutable</key><string>$name</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
  plutil -lint -s "$app/Contents/Info.plist"
  codesign --force --sign - "$app"
  echo "$app"
done
