#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")"
target="${1:-universal-apple-darwin}"
bundle="src-tauri/target/$target/release/bundle"
app="$bundle/macos/LDM Fast.app"
version="$(node -p "require('./package.json').version")"
arch="${target%-apple-darwin}"
output="$bundle/dmg/LDM Fast_${version}_${arch}.dmg"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

test -d "$app"
mkdir -p "$bundle/dmg"
ditto "$app" "$stage/LDM Fast.app"
ln -s /Applications "$stage/Applications"
sync

for attempt in 1 2 3; do
  if hdiutil create -volname 'LDM Fast' -srcfolder "$stage" -format UDZO -ov "$output"; then
    hdiutil verify "$output"
    echo "DMG: $output"
    exit 0
  fi
  sleep 5
done
echo 'DMG 创建失败' >&2
exit 1
