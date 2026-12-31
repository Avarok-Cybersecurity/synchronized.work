#!/usr/bin/env bash
# The public names of the setup line, on this machine: one TLS web server for all three, at the
# address tools/one-line-e2e.sh gives them in /etc/hosts and no other, with a
# certificate this machine trusts for the length of the job (tools/one-line-e2e.sh, as root).
#   tools/one-line-web.sh <node port> <issuer port>      files from /srv/one-line
set -euo pipefail
[ "${GITHUB_ACTIONS:-}${SUDO_USER:-}" = runner ] || { echo "for a CI runner only" >&2; exit 2; }
node=$1 issuer=$2 tls=/etc/one-line
names=DNS:synchronized.work,DNS:github.com,DNS:work.avarok.net
mkdir -p "$tls"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 1 -subj "/CN=one-line CA" \
  -addext keyUsage=critical,keyCertSign -keyout "$tls/ca.key" -out "$tls/ca.crt" 2>/dev/null
openssl req -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -subj "/CN=synchronized.work" \
  -keyout "$tls/web.key" -out "$tls/web.csr" 2>/dev/null
openssl x509 -req -in "$tls/web.csr" -CA "$tls/ca.crt" -CAkey "$tls/ca.key" -CAcreateserial -days 1 \
  -extfile <(printf 'subjectAltName=%s\nextendedKeyUsage=serverAuth\n' "$names") -out "$tls/web.crt" 2>/dev/null
cp "$tls/ca.crt" /usr/local/share/ca-certificates/one-line.crt
update-ca-certificates >/dev/null
cat > /etc/nginx/conf.d/one-line.conf <<EOF
ssl_certificate $tls/web.crt;
ssl_certificate_key $tls/web.key;
# As the public addresses: the hybrid sw-mcp insists on, and X25519 for curl and older clients.
ssl_ecdh_curve X25519MLKEM768:X25519;
server {
  listen 127.0.0.1:443 ssl; server_name synchronized.work;
  location = /install.sh { root /srv/one-line; }
  location = /citadel {
    proxy_pass http://127.0.0.1:$node; proxy_http_version 1.1; proxy_read_timeout 1h;
    proxy_set_header Upgrade \$http_upgrade; proxy_set_header Connection upgrade; proxy_set_header Host \$host;
  }
}
server {
  listen 127.0.0.1:443 ssl; server_name github.com;
  location /Avarok-Cybersecurity/synchronized.work/releases/latest/download/ { alias /srv/one-line/; }
}
server {
  listen 127.0.0.1:443 ssl; server_name work.avarok.net;
  location / { proxy_pass http://127.0.0.1:$issuer; }
}
EOF
nginx -t
systemctl stop nginx
# Only what holds this address: the runner has a proxy of its own on another one.
for _ in $(seq 60); do
  holder="$(ss -Hltnp 'sport = :443' | awk '$4 ~ /^(127\.0\.0\.1|0\.0\.0\.0|\*|\[::\]):443$/')"
  [ -n "$holder" ] || break
  echo "port 443 is held by: $holder"; sleep 2
done
systemctl start nginx
