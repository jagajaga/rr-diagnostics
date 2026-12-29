#!/bin/bash
set -euo pipefail
version=2.11.1
digest=d1ab0b72bb04127d1bc3c530a65521a69399149c772d18937e4b5a18a73ade98
archive="out/Sparkle-$version.tar.xz"
mkdir -p out
if [[ ! -f "$archive" ]]; then
  curl --proto '=https' --proto-redir '=https' --retry 3 -fsSL \
    "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz" \
    -o "$archive.tmp"
  mv "$archive.tmp" "$archive"
fi
echo "$digest  $archive" | shasum -a 256 -c -
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
tar -xf "$archive" -C "$tmp" Sparkle.framework LICENSE
rm -rf out/Sparkle.framework
ditto "$tmp/Sparkle.framework" out/Sparkle.framework
cp "$tmp/LICENSE" out/Sparkle-LICENSE
