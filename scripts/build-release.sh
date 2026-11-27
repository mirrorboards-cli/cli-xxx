#!/usr/bin/env bash
# The release archive of xxx for this system: xxx-<os>-<arch>.tar.gz and its .sha256 in
# $WORK/$VERSION. xxx needs only the system's libraries (no YubiKey library: it opens no vault
# itself). Run from the root of the workspace layout (<root>/mirrorboards-core/mirrorboards-cli/
# cli-xxx and its path dependencies); CI runs it in .github/workflows/release.yml on macOS arm64
# and in Debian bookworm on Linux x64.
set -euo pipefail

ROOT="${ROOT:-$PWD}"
WORK="${WORK:-${RUNNER_TEMP:-/tmp}/xxx-release}"
VERSION="${VERSION:?set VERSION, e.g. v0.1.0}"

case "$(uname -s)" in
  Darwin) os=macos ;;
  Linux) os=linux ;;
  *) echo "no release of xxx for $(uname -s)" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  arm64 | aarch64) arch=arm64 ;;
  x86_64) arch=x64 ;;
  *) echo "no release of xxx for the processor $(uname -m)" >&2; exit 1 ;;
esac
archive="xxx-$os-$arch.tar.gz"

export CARGO_TARGET_DIR="$WORK/target"
if [ "$os" = macos ]; then
  export MACOSX_DEPLOYMENT_TARGET=15.0
fi
(cd "$ROOT/mirrorboards-core/mirrorboards-cli/cli-xxx" && cargo build --release --locked)
binary="$CARGO_TARGET_DIR/release/xxx"

out="$WORK/$VERSION"
mkdir -p "$out/pkg"
cp "$binary" "$out/pkg/xxx"
strip "$out/pkg/xxx"

if [ "$os" = macos ]; then
  # Stripping breaks the linker's ad-hoc signature; sign it ad hoc again.
  codesign -s - -f "$out/pkg/xxx"
  codesign -v "$out/pkg/xxx"

  # Only the system's libraries.
  otool -L "$out/pkg/xxx"
  if otool -L "$out/pkg/xxx" | tail -n +2 | awk '{print $1}' | grep -vE '^(/usr/lib/|/System/Library/)'; then
    echo "xxx links a library that is not the system's" >&2
    exit 1
  fi
else
  ldd "$out/pkg/xxx"
fi
"$out/pkg/xxx" version

cd "$out"
COPYFILE_DISABLE=1 tar -czf "$archive" -C pkg xxx
if command -v shasum > /dev/null 2>&1; then
  shasum -a 256 "$archive" > "$archive.sha256"
else
  sha256sum "$archive" > "$archive.sha256"
fi
rm -rf pkg
echo "$out/$archive"
