#!/bin/bash
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "请在 macOS 上运行此脚本。" >&2
  exit 1
fi

cd "$(dirname "$0")"
case "${1:-universal}" in
  universal)
    target=universal-apple-darwin
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    ;;
  apple)
    target=aarch64-apple-darwin
    rustup target add "$target"
    ;;
  intel)
    target=x86_64-apple-darwin
    rustup target add "$target"
    ;;
  *) echo "用法：bash build-macos.sh [universal|apple|intel]" >&2; exit 1 ;;
esac

npm ci
npm run tauri -- build --target "$target" --bundles app --no-sign
bash package-macos-dmg.sh "$target"
echo "构建结果在 src-tauri/target/$target/release/bundle/"
