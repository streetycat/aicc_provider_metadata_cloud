#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
test_root="$(mktemp -d)"
case "$test_root" in
  /tmp/*|/var/tmp/*) ;;
  *)
    printf 'refusing to use unexpected temporary directory: %s\n' "$test_root" >&2
    exit 1
    ;;
esac
trap 'rm -rf -- "$test_root"' EXIT

bash -n "$script_dir/create-standalone-cloud-bundle.sh"
bash -n "$script_dir/install-standalone-cloud-bundle.sh"

bash "$script_dir/create-standalone-cloud-bundle.sh" \
  --host metadata-cloud.test \
  --aicc-zone-host test.buckyos.io \
  --output "$test_root/lan" \
  --tls-mode lan-ca

openssl verify -CAfile "$test_root/lan/tls/lan-ca.crt" \
  "$test_root/lan/tls/fullchain.pem" >/dev/null
openssl x509 -in "$test_root/lan/tls/fullchain.pem" -noout \
  -ext subjectAltName | grep -Fq 'DNS:metadata-cloud.test'

public_x="$({ openssl pkey \
  -in "$test_root/lan/private/zone-publish.pem" \
  -pubout -outform DER; } | tail -c 32 | openssl base64 -A \
  | tr '+/' '-_' | tr -d '=')"
grep -Fq "\"x\": \"$public_x\"" \
  "$test_root/lan/public/.well-known/did.json"
grep -Fq '"zone:publish"' "$test_root/lan/public/.well-known/did.json"
if command -v python3 >/dev/null 2>&1 && python3 --version >/dev/null 2>&1; then
  python3 -m json.tool "$test_root/lan/public/.well-known/did.json" >/dev/null
  python3 -m json.tool "$test_root/lan/config/config.json" >/dev/null
  python3 -m json.tool "$test_root/lan/config/store_layout.json" >/dev/null
fi

if bash "$script_dir/create-standalone-cloud-bundle.sh" \
  --host metadata-cloud.test \
  --aicc-zone-host test.buckyos.io \
  --output "$test_root/lan" \
  --tls-mode lan-ca >/dev/null 2>&1; then
  printf '%s\n' 'generator unexpectedly overwrote an existing bundle' >&2
  exit 1
fi

bash "$script_dir/create-standalone-cloud-bundle.sh" \
  --host metadata.example.com \
  --aicc-zone-host client.example.net \
  --output "$test_root/acme" \
  --tls-mode acme \
  --acme-email admin@example.com

test ! -e "$test_root/acme/tls/privkey.pem"
grep -Fq 'account: admin@example.com' \
  "$test_root/acme/config/cyfs-gateway.yaml"
grep -Fq 'host: metadata.example.com' \
  "$test_root/acme/config/cyfs-gateway.yaml"
grep -Fq 'challenge_type: tls-alpn-01' \
  "$test_root/acme/config/cyfs-gateway.yaml"
grep -Fq 'hosts:' "$test_root/lan/config/cyfs-gateway.yaml"
grep -Fq 'host: metadata-cloud.test' \
  "$test_root/lan/config/cyfs-gateway.yaml"
grep -Fq -- '- metadata.example.com' \
  "$test_root/acme/config/cyfs-gateway.yaml"
if grep -Fq 'certs:' "$test_root/lan/config/cyfs-gateway.yaml" ||
  grep -Fq 'acme_type:' "$test_root/acme/config/cyfs-gateway.yaml"; then
  printf '%s\n' 'generator emitted legacy TLS host configuration' >&2
  exit 1
fi

if bash "$script_dir/create-standalone-cloud-bundle.sh" \
  --host INVALID_HOST \
  --output "$test_root/invalid" \
  --tls-mode acme \
  --acme-email invalid >/dev/null 2>&1; then
  printf '%s\n' 'generator unexpectedly accepted invalid input' >&2
  exit 1
fi

if bash "$script_dir/create-standalone-cloud-bundle.sh" \
  --host metadata.test.buckyos.io \
  --aicc-zone-host test.buckyos.io \
  --output "$test_root/in-zone" \
  --tls-mode lan-ca >/dev/null 2>&1; then
  printf '%s\n' 'generator unexpectedly accepted a cloud host inside the AICC Zone' >&2
  exit 1
fi

printf '%s\n' 'standalone tool checks passed'
