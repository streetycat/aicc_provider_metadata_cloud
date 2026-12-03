#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  sudo install-standalone-cloud-bundle.sh BUNDLE_DIR

This installs configuration and identity material only. It does not install,
enable, or start cyfs-gateway or provider-metadata-cloud.
EOF
}

die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

[[ $# -eq 1 ]] || {
  usage >&2
  exit 2
}
[[ ${EUID:-$(id -u)} -eq 0 ]] || die "run this installer as root"

bundle_dir="$(cd "$1" && pwd -P)"
for path in \
  private/zone-publish.pem \
  public/.well-known/did.json \
  config/config.json \
  config/store_layout.json \
  config/cyfs-gateway.yaml \
  systemd/provider-metadata-gateway.service \
  systemd/provider-metadata-publish.service \
  systemd/provider-metadata-publish.timer; do
  [[ -f "$bundle_dir/$path" ]] || die "bundle file is missing: $path"
done

openssl pkey -in "$bundle_dir/private/zone-publish.pem" -check -noout >/dev/null
public_x="$({ openssl pkey -in "$bundle_dir/private/zone-publish.pem" \
  -pubout -outform DER; } | tail -c 32 | openssl base64 -A \
  | tr '+/' '-_' | tr -d '=')"
grep -Fq "\"x\": \"$public_x\"" \
  "$bundle_dir/public/.well-known/did.json" ||
  die "DID document public key does not match zone-publish.pem"

if ! getent group provider-metadata >/dev/null; then
  groupadd --system provider-metadata
fi
if ! id provider-metadata >/dev/null 2>&1; then
  useradd --system --gid provider-metadata --home-dir /nonexistent \
    --shell /usr/sbin/nologin provider-metadata
fi

install -d -o root -g provider-metadata -m 0750 \
  /etc/provider-metadata-cloud /etc/provider-metadata-cloud/tls
install -d -o provider-metadata -g provider-metadata -m 0750 \
  /var/lib/provider-metadata-cloud/inbox \
  /var/lib/provider-metadata-cloud/public/.well-known \
  /var/lib/provider-metadata-cloud/state \
  /var/lib/provider-metadata-cloud/named-store \
  /var/lib/provider-metadata-cloud/gateway-runtime

install -o root -g provider-metadata -m 0640 \
  "$bundle_dir/private/zone-publish.pem" \
  /etc/provider-metadata-cloud/zone-publish.pem
install -o root -g provider-metadata -m 0640 \
  "$bundle_dir/config/config.json" \
  /etc/provider-metadata-cloud/config.json
install -o root -g provider-metadata -m 0640 \
  "$bundle_dir/config/store_layout.json" \
  /etc/provider-metadata-cloud/store_layout.json
install -o root -g provider-metadata -m 0640 \
  "$bundle_dir/config/cyfs-gateway.yaml" \
  /etc/provider-metadata-cloud/cyfs-gateway.yaml
install -o provider-metadata -g provider-metadata -m 0644 \
  "$bundle_dir/public/.well-known/did.json" \
  /var/lib/provider-metadata-cloud/public/.well-known/did.json

if [[ -f "$bundle_dir/tls/privkey.pem" ]]; then
  [[ -f "$bundle_dir/tls/fullchain.pem" ]] || die "TLS certificate is missing"
  install -o root -g provider-metadata -m 0640 \
    "$bundle_dir/tls/privkey.pem" \
    /etc/provider-metadata-cloud/tls/privkey.pem
  install -o root -g provider-metadata -m 0644 \
    "$bundle_dir/tls/fullchain.pem" \
    /etc/provider-metadata-cloud/tls/fullchain.pem
fi

install -o root -g root -m 0644 "$bundle_dir/systemd/"*.service \
  "$bundle_dir/systemd/"*.timer /etc/systemd/system/
systemctl daemon-reload

printf '%s\n' 'standalone cloud configuration installed'
printf '%s\n' 'next steps:'
printf '%s\n' '  1. install /usr/local/bin/cyfs-gateway and provider-metadata-cloud'
printf '%s\n' '  2. copy the AICC driver_metadata tree into /var/lib/provider-metadata-cloud/inbox/'
printf '%s\n' '  3. run provider-metadata-cloud lock, then start provider-metadata-publish.service'
printf '%s\n' '  4. run: sudo systemctl enable --now provider-metadata-gateway.service'
printf '%s\n' '  5. optionally enable provider-metadata-publish.timer'
