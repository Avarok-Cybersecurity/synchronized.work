#!/usr/bin/env bash
# Types the documented setup line, unchanged, into a real tmux as a person on a machine with no
# screen, in a shell whose PATH lacks ~/.local/bin and that names no service manager:
#   curl -fsSL https://synchronized.work/install.sh | sh && ~/.local/bin/sw-mcp setup
#   archive <version> <dist>  Linux. Before a release: the installer of this checkout and the
#       archive in <dist>, up to the link and the real issuer's refusal of a code nobody was given
#   stand-ins <version>       Linux. The whole of it, with systemd and Claude Code as they really
#       are, the production node and a test issuer. sw-mcp accepts only the web roots built into
#       it, so this one is built from this checkout with one more: this machine's
#   live <version>            Linux or macOS. After a release: as `archive`, on what is published
# On Linux it makes a user `claude` with the home /workspace: for a throwaway machine only.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "this changes the machine: run it on a CI runner" >&2; exit 2; }
mode=$1 version=$2 dist=${3:-}
line='curl -fsSL https://synchronized.work/install.sh | sh && ~/.local/bin/sw-mcp setup'
work="$(mktemp -d)"
serving=
finish() {
  status=$?
  if [ "$status" -ne 0 ]; then
    echo "--- the screen"; screen || true
    [ ! -f "$work/serve.log" ] || { echo "--- the stand-ins"; tail -60 "$work/serve.log"; }
    [ ! -f /var/log/nginx/error.log ] || sudo tail -20 /var/log/nginx/error.log
  fi
  [ -z "$serving" ] || kill "$serving" 2>/dev/null || true
  [ ! -f "$work/hosts" ] || sudo cp "$work/hosts" /etc/hosts
}
trap finish EXIT

if [ "$(uname -s)" = Linux ]; then
  user=claude home=/workspace
  sudo useradd --create-home --home-dir "$home" --shell /bin/bash "$user"
  sudo loginctl enable-linger "$user"
  as() { sudo -u "$user" env -i HOME="$home" USER="$user" SHELL=/bin/bash LANG=C.UTF-8 TERM=xterm-256color PATH=/usr/local/bin:/usr/bin:/bin "$@"; }
else
  user="$(id -un)" home="$work/home"
  mkdir -p "$home"
  as() { env -i HOME="$home" USER="$user" SHELL=/bin/zsh LANG=en_US.UTF-8 TERM=xterm-256color PATH="$(dirname "$(command -v tmux)"):/usr/bin:/bin" "$@"; }
fi
user_systemctl() { as env XDG_RUNTIME_DIR="/run/user/$(id -u "$user")" systemctl --user "$@"; }
tm() { as tmux -L one-line "$@"; }
screen() { tm capture-pane -p -J -S -; }
type_line() { tm send-keys -l "$1"; tm send-keys Enter; }
# Waits until the last words on the screen are $1.
until_asked() {
  for _ in $(seq 180); do
    if screen | grep -v '^ *$' | tail -1 | grep -qF -- "$1"; then return; fi
    sleep 1
  done
  echo "::error::never saw: $1"; exit 1
}
must() { grep -qF -- "$1" <<<"$2" || { echo "::error::missing: $1"; echo "$2"; exit 1; }; }

node=9 issuer=9 names="synchronized.work github.com"
if [ "$mode" = stand-ins ]; then
  names="$names work.avarok.net" dist="$work/dist" asset="sw-mcp-linux-$([ "$(uname -m)" = aarch64 ] && echo arm64 || echo x64).tar.gz"
  # The published release, for the update at the end, while its address still leads there.
  curl -fsSL "https://github.com/Avarok-Cybersecurity/synchronized.work/releases/latest/download/$asset" | tar -xz -C "$work" ./sw-mcp
  cargo build --locked -p sw-mcp --features reqwest/rustls-tls-native-roots
  mkdir -p "$dist"
  tar -czf "$dist/$asset" -C "$PWD/target/debug" sw-mcp -C "$PWD/release" config.toml
  (cd "$dist" && sha256sum "$asset" > "$asset.sha256")
  as bash -c 'cd && curl -fsSL https://claude.ai/install.sh | bash'
  as test -x "$home/.local/bin/claude"
  cargo test --locked -p sw-mcp --test one_line_stand_ins --no-run
  ONE_LINE_PORTS="$work/ports" cargo test --locked -p sw-mcp --test one_line_stand_ins -- --ignored --nocapture > "$work/serve.log" 2>&1 &
  serving=$!
  for _ in $(seq 120); do [ -s "$work/ports" ] && break; sleep 1; done
  read -r node issuer < "$work/ports"
fi
if [ "$mode" != live ]; then
  sudo mkdir -p /srv/one-line
  sudo cp site/public/install.sh "$dist"/sw-mcp-linux-* /srv/one-line/
  # sw-mcp goes through this server in `stand-ins` only: there it speaks the hybrid sw-mcp insists on, as the public
  # addresses do, and X25519 for curl. `archive` only fetches from it, on an older system whose OpenSSL has no hybrid.
  groups=auto; [ "$mode" != stand-ins ] || groups=X25519MLKEM768:X25519
  sudo tools/one-line-web.sh "$node" "$issuer" "$groups"
  cp /etc/hosts "$work/hosts"
  echo "127.0.0.1 $names" | sudo tee -a /etc/hosts >/dev/null
fi

cd /
tm -f /dev/null new-session -d -x 80 -y 45 "$([ "$user" = claude ] && echo 'bash --norc --noprofile' || echo 'zsh -f')"
# Controls: nothing of the person's own is on PATH, and no service manager is named.
type_line 'cd; command -v sw-mcp claude; echo "found: $? runtime: ${XDG_RUNTIME_DIR:-none}"'
sleep 3
must 'found: 1 runtime: none' "$(screen)"

type_line "$line"
until_asked 'Code:'
seen="$(screen)"
must "Installed $home/.local/bin/sw-mcp (sw-mcp $version)" "$seen"
grep -qE '^https://work\.avarok\.net/s#[A-Za-z0-9_-]{43}\.[a-z0-9-]+$' <<<"$(sed 's/ *$//' <<<"$seen")" || { echo "::error::no link on a line of its own"; exit 1; }
type_line 'K7QM-2XRB'
for _ in $(seq 60); do screen | grep -qF 'does not know that code' && break; sleep 1; done
must 'does not know that code' "$(screen)"
if [ "$mode" != stand-ins ]; then
  [ "$mode" = archive ] || curl -fsS -o /dev/null https://work.avarok.net/s
  tm send-keys C-c
  screen
  exit
fi

until_asked 'Code:'
type_line 'K7QM-2XRA'
until_asked 'at every login? [Y/n]'
tm send-keys Enter
until_asked 'to all your sessions? [Y/n]'
tm send-keys Enter
for _ in $(seq 120); do screen | grep -qE 'This machine is ready|not finished' && break; sleep 1; done
screen
seen="$(screen)"
must 'Sign-in: done now' "$seen"
must 'Service: installed and running.' "$seen"
must 'Claude Code: added.' "$seen"
must '(this one)' "$seen"
must 'This machine is ready' "$seen"
known="$(as "$home/.local/bin/claude" mcp get synchronized-work)"
echo "$known"
must "Command: $home/.local/bin/sw-mcp" "$known"
must 'Args: serve --channel' "$known"
# Claude Code starts no server in a folder nobody trusted yet, so what it was given is started here.
hello='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"one-line","version":"1"}}}'
must '"serverInfo"' "$({ echo "$hello"; sleep 5; } | as "$home/.local/bin/sw-mcp" serve --channel)"
user_systemctl is-active work.synchronized.sw-mcp.service

# The same line again, on a machine that runs the published release, updates it: it asks nothing,
# and the daemon that answers is the new one.
before="$("$work/sw-mcp" --version)"
sudo install -o "$user" -g "$user" -m 0755 "$work/sw-mcp" "$home/.local/bin/sw-mcp"
user_systemctl restart work.synchronized.sw-mcp.service
wanted='Service: restarted, to run this version.'
[ "$before" != "sw-mcp $version" ] || wanted='Service: already set up, at every login.'
for _ in $(seq 60); do as "$home/.local/bin/sw-mcp" device list | grep -q '"online": *true' && break; sleep 1; done
type_line 'clear'; sleep 1; tm clear-history
type_line "$line"
for _ in $(seq 120); do screen | grep -qF 'This machine is ready' && break; sleep 1; done
seen="$(screen)"
echo "$seen"
must 'This machine is ready' "$seen"
must "$wanted" "$seen"
if grep -qF '[Y/n]' <<<"$seen"; then echo "::error::asked again"; exit 1; fi
must "\"version\": \"$version\"" "$(as "$home/.local/bin/sw-mcp" device list)"
