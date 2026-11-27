#!/bin/sh
# Installs xxx, the new command line of Mirrorboards, from its newest release on GitHub:
#
#   curl -fsSL https://raw.githubusercontent.com/mirrorboards-cli/cli-xxx/main/install.sh | sh
#
# It goes to /usr/local/bin when this user may write there, else to ~/.local/bin; XXX_INSTALL_DIR
# chooses another folder. The archive of this system is checked against the release's sha256, and
# only an archive whose signature the release carries is installed. Afterwards `xxx update` keeps
# it up to date, and it checks each signature against the release keys built into xxx. This
# script comes from the same repository as the releases, so it checks only that the signature
# names this archive.
#
# xxx lives beside xx: this script leaves xx, and git's helper git-remote-xgit, as they are.
#
# On Linux xxx needs glibc 2.36 or newer and libfido2 (Debian, Ubuntu: apt install libfido2-1).
set -eu

repository="mirrorboards-cli/cli-xxx"

case "$(uname -s)" in
  Darwin) os=macos ;;
  Linux) os=linux ;;
  *) echo "xxx: no release for $(uname -s)" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  arm64 | aarch64) arch=arm64 ;;
  x86_64) arch=x64 ;;
  *) echo "xxx: no release for the processor $(uname -m)" >&2; exit 1 ;;
esac

asset="xxx-$os-$arch.tar.gz"
releases="https://github.com/$repository/releases/latest/download"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if ! curl -fsSL "$releases/$asset" -o "$work/$asset"; then
  echo "xxx: the newest release has no $asset" >&2
  exit 1
fi
curl -fsSL "$releases/$asset.sha256" -o "$work/$asset.sha256"

expected="$(cut -d ' ' -f 1 < "$work/$asset.sha256")"
if command -v shasum > /dev/null 2>&1; then
  actual="$(shasum -a 256 "$work/$asset" | cut -d ' ' -f 1)"
else
  actual="$(sha256sum "$work/$asset" | cut -d ' ' -f 1)"
fi
if [ "$expected" != "$actual" ]; then
  echo "xxx: the download's sha256 is $actual, but the release says $expected; nothing was installed" >&2
  exit 1
fi

if ! curl -fsSL "$releases/$asset.sig" -o "$work/$asset.sig"; then
  echo "xxx: the newest release carries no signature of $asset; xxx installs only signed releases" >&2
  exit 1
fi
if ! grep -q "\"sha256\": \"$actual\"" "$work/$asset.sig"; then
  echo "xxx: the release's signature names another archive than the one downloaded; nothing was installed" >&2
  exit 1
fi

tar -xzf "$work/$asset" -C "$work"

# A program that does not start here is not installed, e.g. on Linux without libfido2.
if ! "$work/xxx" version > /dev/null 2>&1; then
  echo "xxx does not run on this computer; on Linux it needs glibc 2.36 or newer and libfido2 (Debian, Ubuntu: apt install libfido2-1):" >&2
  "$work/xxx" version >&2 || true
  exit 1
fi

folder="${XXX_INSTALL_DIR:-}"
if [ -z "$folder" ]; then
  if [ -d /usr/local/bin ] && [ -w /usr/local/bin ]; then
    folder=/usr/local/bin
  else
    folder="$HOME/.local/bin"
  fi
fi
mkdir -p "$folder"
install -m 0755 "$work/xxx" "$folder/xxx"
# Pulumi's Rust language host, which xxx mirrorboard deploy runs Pulumi with; releases before
# 0.2.0 carry xxx alone.
if [ -f "$work/pulumi-language-rust" ]; then
  install -m 0755 "$work/pulumi-language-rust" "$folder/pulumi-language-rust"
fi
echo "xxx installed in $folder/xxx: $("$folder/xxx" version)"

# Tab completion for the shell the person logs in with. The shell asks xxx at every Tab, so the
# completion knows this computer's vaults and identities; reinstalling keeps it as it is.
login_shell="$(basename "${SHELL:-}")"
case "$login_shell" in
  fish)
    completions="${XDG_CONFIG_HOME:-$HOME/.config}/fish/completions"
    mkdir -p "$completions"
    "$folder/xxx" completion fish > "$completions/xxx.fish"
    echo "Tab completion for fish: $completions/xxx.fish"
    ;;
  zsh)
    line='command -v xxx > /dev/null && source <(xxx completion zsh)'
    if ! grep -qsF "$line" "$HOME/.zshrc"; then
      printf '\n# Tab completion of xxx\n%s\n' "$line" >> "$HOME/.zshrc"
    fi
    echo "Tab completion for zsh: ~/.zshrc (new shells)"
    ;;
  *)
    echo "Tab completion: xxx completion fish|zsh|bash prints the script for your shell"
    ;;
esac
case ":$PATH:" in
  *":$folder:"*) ;;
  *) echo "add $folder to your PATH, e.g. in ~/.zshrc: export PATH=\"$folder:\$PATH\"" ;;
esac
