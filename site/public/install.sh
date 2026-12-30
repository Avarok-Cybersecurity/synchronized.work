#!/bin/sh
# Installs sw-mcp, the synchronized.work MCP, from its latest GitHub release:
#   curl -fsSL https://synchronized.work/install.sh | sh && ~/.local/bin/sw-mcp setup
# It downloads the archive for this machine, checks its SHA-256 and (when the GitHub CLI is
# installed) its build attestation, puts sw-mcp in ~/.local/bin (or $SW_MCP_BIN_DIR), and
# writes ~/.synchronized/config.toml if there is none yet. Nothing runs as root.
# The asset names are the ones .github/workflows/release.yml publishes.
set -eu

# A link that goes quiet is given up after 30 seconds instead of waited on for ever.
fetch() {
  curl -fsSL --connect-timeout 30 --speed-limit 1 --speed-time 30 -o "$tmp/$1" "$base/$1" && return
  echo "Could not download $1. Nothing was installed; run the same line again." >&2
  exit 1
}

# Called on the last line, so that a script cut short by a dropped link runs nothing.
install() {
repo="Avarok-Cybersecurity/synchronized.work"
base="https://github.com/$repo/releases/latest/download"

case "$(uname -s)/$(uname -m)" in
  Darwin/arm64) asset=sw-mcp-macos-arm64.tar.gz ;;
  Darwin/x86_64) asset=sw-mcp-macos-x64.tar.gz ;;
  Linux/x86_64) asset=sw-mcp-linux-x64.tar.gz ;;
  Linux/aarch64 | Linux/arm64) asset=sw-mcp-linux-arm64.tar.gz ;;
  MINGW*|MSYS*|CYGWIN*)
    echo "On Windows, install the native build from PowerShell: irm https://synchronized.work/install.ps1 | iex" >&2
    exit 1
    ;;
  *)
    echo "sw-mcp has no build for $(uname -s) $(uname -m) yet." >&2
    exit 1
    ;;
esac

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM
echo "Downloading $asset"
fetch "$asset"
fetch "$asset.sha256"

if command -v shasum >/dev/null 2>&1; then
  (cd "$tmp" && shasum -a 256 -c "$asset.sha256")
else
  (cd "$tmp" && sha256sum -c "$asset.sha256")
fi

# gh before 2.49, which Ubuntu 24.04 ships, has no `attestation`.
if command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1 && gh attestation verify --help >/dev/null 2>&1; then
  gh attestation verify "$tmp/$asset" --repo "$repo"
else
  echo "note: the checksum matches; install the GitHub CLI (gh) 2.49 or newer and sign in to it to also verify where it was built."
fi

mkdir -p "$tmp/x"
tar -xzf "$tmp/$asset" -C "$tmp/x"
dest="${SW_MCP_BIN_DIR:-$HOME/.local/bin}"
mkdir -p "$dest"
cp "$tmp/x/sw-mcp" "$dest/sw-mcp.new"
chmod 0755 "$dest/sw-mcp.new"
mv "$dest/sw-mcp.new" "$dest/sw-mcp"
echo "Installed $dest/sw-mcp ($("$dest/sw-mcp" --version))"

home="$HOME/.synchronized"
if [ -f "$home/config.toml" ]; then
  echo "Kept your existing $home/config.toml"
else
  # The host name without its domain; `uname -n` because minimal Linux images lack `hostname`.
  slug="$(uname -n | cut -d. -f1 | tr '[:upper:]' '[:lower:]' | cut -c1-64 | sed 's/[^a-z0-9-]/-/g; s/^-*//; s/-*$//')"
  [ -n "$slug" ] || slug=device
  mkdir -p "$home"
  chmod 0700 "$home"
  sed "s/DEVICE_SLUG/$slug/" "$tmp/x/config.toml" > "$home/config.toml"
  chmod 0600 "$home/config.toml"
  echo "Wrote $home/config.toml (this machine is \"$slug\")"
fi

# The file a login shell reads: zsh, macOS's own, does not read ~/.profile.
case "${SHELL:-}" in */zsh) profile="~/.zprofile" ;; *) profile="~/.profile" ;; esac
case ":$PATH:" in
  *":$dest:"*) setup="sw-mcp setup" ;;
  *)
    setup="$dest/sw-mcp setup"
    echo "To type just sw-mcp from your next login on: echo 'export PATH=\"$dest:\$PATH\"' >> $profile"
    ;;
esac
# It asks questions, and under `curl | sh` standard input is this script: so it is named here and
# run by the rest of the documented line.
echo "Next, unless it starts by itself now: $setup"
}

install
