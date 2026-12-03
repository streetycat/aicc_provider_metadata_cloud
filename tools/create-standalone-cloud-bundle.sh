#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  create-standalone-cloud-bundle.sh --host HOST --output DIR [options]

Options:
  --tls-mode lan-ca|acme   TLS mode (default: lan-ca)
  --acme-email EMAIL      Required when --tls-mode acme is used
  --aicc-zone-host HOST   Reject a cloud host inside this BuckyOS Zone
  --help                  Show this help

Run this tool on a machine controlled by the operator. DIR must not exist.
The generated private keys must not be committed to Git or sent over an
untrusted channel.
EOF
}

die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

require_command() {
  command -v "$1" >/dev/null 2>&1 || die "required command not found: $1"
}

validate_host() {
  local host="$1" label
  [[ ${#host} -le 253 ]] || die "host is longer than 253 characters"
  [[ "$host" =~ ^[a-z0-9]([a-z0-9.-]*[a-z0-9])?$ ]] ||
    die "host must be a lowercase ASCII DNS hostname"
  [[ "$host" == *.* ]] || die "host must contain at least one dot"
  IFS='.' read -r -a labels <<<"$host"
  for label in "${labels[@]}"; do
    [[ -n "$label" && ${#label} -le 63 ]] || die "invalid DNS label in host"
    [[ "$label" != -* && "$label" != *- ]] || die "DNS labels cannot start or end with '-'"
  done
}

host=''
output_dir=''
tls_mode='lan-ca'
acme_email=''
aicc_zone_host=''

while [[ $# -gt 0 ]]; do
  case "$1" in
    --host)
      [[ $# -ge 2 ]] || die "--host requires a value"
      host="$2"
      shift 2
      ;;
    --output)
      [[ $# -ge 2 ]] || die "--output requires a value"
      output_dir="$2"
      shift 2
      ;;
    --tls-mode)
      [[ $# -ge 2 ]] || die "--tls-mode requires a value"
      tls_mode="$2"
      shift 2
      ;;
    --acme-email)
      [[ $# -ge 2 ]] || die "--acme-email requires a value"
      acme_email="$2"
      shift 2
      ;;
    --aicc-zone-host)
      [[ $# -ge 2 ]] || die "--aicc-zone-host requires a value"
      aicc_zone_host="$2"
      shift 2
      ;;
    --help|-h)
      usage
      exit 0
      ;;
    *)
      die "unknown argument: $1"
      ;;
  esac
done

[[ -n "$host" ]] || die "--host is required"
[[ -n "$output_dir" ]] || die "--output is required"
[[ "$tls_mode" == 'lan-ca' || "$tls_mode" == 'acme' ]] ||
  die "--tls-mode must be lan-ca or acme"
if [[ "$tls_mode" == 'acme' ]]; then
  [[ "$acme_email" =~ ^[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}$ ]] ||
    die "--acme-email is required for ACME mode"
fi

validate_host "$host"
if [[ -n "$aicc_zone_host" ]]; then
  validate_host "$aicc_zone_host"
  if [[ "$host" == "$aicc_zone_host" || "$host" == *."$aicc_zone_host" ]]; then
    die "cloud host must not be the AICC Zone host or one of its subdomains"
  fi
fi
require_command openssl
require_command tail
require_command tr
require_command date

[[ ! -e "$output_dir" ]] || die "output already exists: $output_dir"
umask 077
mkdir -p "$output_dir/private" "$output_dir/public/.well-known" \
  "$output_dir/config" "$output_dir/systemd" "$output_dir/tls"

private_key="$output_dir/private/zone-publish.pem"
openssl genpkey -algorithm ED25519 -out "$private_key"
openssl pkey -in "$private_key" -check -noout >/dev/null
public_x="$({ openssl pkey -in "$private_key" -pubout -outform DER; } \
  | tail -c 32 | openssl base64 -A | tr '+/' '-_' | tr -d '=')"

now="$(date +%s)"
exp="$((now + 315360000))"
did="did:web:$host"

cat >"$output_dir/public/.well-known/did.json" <<EOF
{
  "@context": [
    "https://www.w3.org/ns/did/v1",
    "https://buckyos.org/ns/zone/v1"
  ],
  "id": "$did",
  "verificationMethod": [
    {
      "id": "#main_key",
      "type": "Ed25519VerificationKey2020",
      "controller": "$did",
      "publicKeyJwk": {
        "kty": "OKP",
        "crv": "Ed25519",
        "x": "$public_x"
      }
    }
  ],
  "authentication": ["#main_key"],
  "assertionMethod": ["#main_key"],
  "capabilityInvocation": ["#main_key"],
  "exp": $exp,
  "iat": $now,
  "version_seq": 0,
  "keyScope": {
    "zone:publish": ["#main_key"]
  },
  "hostname": "$host",
  "owner": "$did",
  "oods": [],
  "boot_jwt": ""
}
EOF

cat >"$output_dir/config/config.json" <<EOF
{
  "host": "$host",
  "inbox_dir": "/var/lib/provider-metadata-cloud/inbox",
  "publish_dir": "/var/lib/provider-metadata-cloud/public",
  "state_dir": "/var/lib/provider-metadata-cloud/state",
  "store_layout_path": "/etc/provider-metadata-cloud/store_layout.json",
  "store_dir": "/var/lib/provider-metadata-cloud/named-store",
  "signing_key_path": "/etc/provider-metadata-cloud/zone-publish.pem",
  "signing_kid": "$did#main_key",
  "publisher": "$did",
  "channel": "stable",
  "snapshot_exp_days": 30
}
EOF

cat >"$output_dir/config/store_layout.json" <<'EOF'
{
  "epoch": 1,
  "stores": [
    {
      "store_id": "provider-metadata-cloud",
      "path": "/var/lib/provider-metadata-cloud/named-store",
      "weight": 1,
      "enabled": true,
      "readonly": false
    }
  ]
}
EOF

if [[ "$tls_mode" == 'lan-ca' ]]; then
  openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072 \
    -out "$output_dir/tls/lan-ca.key"
  MSYS2_ARG_CONV_EXCL='/CN=' openssl req -x509 -new -sha256 -days 3650 \
    -key "$output_dir/tls/lan-ca.key" \
    -out "$output_dir/tls/lan-ca.crt" \
    -subj "/CN=Provider Metadata LAN CA" \
    -addext "basicConstraints=critical,CA:TRUE" \
    -addext "keyUsage=critical,keyCertSign,cRLSign"
  openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072 \
    -out "$output_dir/tls/privkey.pem"
  MSYS2_ARG_CONV_EXCL='/CN=' openssl req -new -sha256 \
    -key "$output_dir/tls/privkey.pem" \
    -out "$output_dir/tls/server.csr" \
    -subj "/CN=$host"
  cat >"$output_dir/tls/server.ext" <<EOF
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
subjectAltName=DNS:$host
EOF
  openssl x509 -req -sha256 -days 825 \
    -in "$output_dir/tls/server.csr" \
    -CA "$output_dir/tls/lan-ca.crt" \
    -CAkey "$output_dir/tls/lan-ca.key" \
    -CAcreateserial \
    -extfile "$output_dir/tls/server.ext" \
    -out "$output_dir/tls/fullchain.pem"
  rm -f "$output_dir/tls/server.csr" "$output_dir/tls/server.ext" \
    "$output_dir/tls/lan-ca.srl"

  cat >"$output_dir/config/cyfs-gateway.yaml" <<EOF
stacks:
  provider_metadata_https:
    protocol: tls
    bind: 0.0.0.0:443
    alpn_protocols:
      - http/1.1
    hosts:
      - host: $host
        cert_path: /etc/provider-metadata-cloud/tls/fullchain.pem
        key_path: /etc/provider-metadata-cloud/tls/privkey.pem
    hook_point:
      main:
        priority: 1
        blocks:
          default:
            priority: 1
            block: |
              http-probe && call-server provider_metadata;
              reject;

servers:
  provider_metadata:
    type: cyfs-dir
    named_store_config_path: /etc/provider-metadata-cloud/store_layout.json
    semantic_root: /var/lib/provider-metadata-cloud/public
    url_prefix: ""
    mode: local-link
    scan_interval_secs: 0
EOF
else
  cat >"$output_dir/config/cyfs-gateway.yaml" <<EOF
acme:
  account: $acme_email
  issuer: https://acme-v02.api.letsencrypt.org/directory
  check_interval: 43200
  renew_before_expiry: 2592000
  hosts:
    - host: $host
      challenge_type: tls-alpn-01

stacks:
  provider_metadata_https:
    protocol: tls
    bind: 0.0.0.0:443
    alpn_protocols:
      - http/1.1
    hosts:
      - $host
    hook_point:
      main:
        priority: 1
        blocks:
          default:
            priority: 1
            block: |
              http-probe && call-server provider_metadata;
              reject;

servers:
  provider_metadata:
    type: cyfs-dir
    named_store_config_path: /etc/provider-metadata-cloud/store_layout.json
    semantic_root: /var/lib/provider-metadata-cloud/public
    url_prefix: ""
    mode: local-link
    scan_interval_secs: 0
EOF
fi

cat >"$output_dir/systemd/provider-metadata-gateway.service" <<'EOF'
[Unit]
Description=CYFS gateway for AICC provider metadata
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=provider-metadata
Group=provider-metadata
Environment=BUCKYOS_ROOT=/var/lib/provider-metadata-cloud/gateway-runtime
WorkingDirectory=/var/lib/provider-metadata-cloud/gateway-runtime
ExecStart=/usr/local/bin/cyfs-gateway --config_file /etc/provider-metadata-cloud/cyfs-gateway.yaml
Restart=on-failure
RestartSec=5s
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
NoNewPrivileges=true
PrivateTmp=true
ProtectHome=true
ProtectSystem=strict
ReadWritePaths=/var/lib/provider-metadata-cloud/named-store /var/lib/provider-metadata-cloud/gateway-runtime
ReadOnlyPaths=/etc/provider-metadata-cloud /var/lib/provider-metadata-cloud/public
InaccessiblePaths=/etc/provider-metadata-cloud/zone-publish.pem

[Install]
WantedBy=multi-user.target
EOF

cat >"$output_dir/systemd/provider-metadata-publish.service" <<'EOF'
[Unit]
Description=Publish BuckyOS provider metadata
After=local-fs.target

[Service]
Type=oneshot
User=provider-metadata
Group=provider-metadata
ExecStart=/usr/local/bin/provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json publish
UMask=0027
NoNewPrivileges=true
PrivateTmp=true
ProtectHome=true
ProtectSystem=strict
ReadWritePaths=/var/lib/provider-metadata-cloud
EOF

cat >"$output_dir/systemd/provider-metadata-publish.timer" <<'EOF'
[Unit]
Description=Periodically publish BuckyOS provider metadata

[Timer]
OnBootSec=2min
OnUnitActiveSec=5min
Persistent=true
RandomizedDelaySec=30s

[Install]
WantedBy=timers.target
EOF

cat >"$output_dir/BUNDLE-README.txt" <<EOF
Standalone provider metadata cloud bundle

Host: $host
DID:  $did
TLS:  $tls_mode
AICC Zone host: ${aicc_zone_host:-not specified}

The cloud host does not need BuckyOS activation or a BuckyOS user/device.
Run install-standalone-cloud-bundle.sh as root on the Ubuntu cloud host.
Install cyfs-gateway and provider-metadata-cloud binaries separately.

Keep private/zone-publish.pem secret. In lan-ca mode, import
tls/lan-ca.crt into every AICC client's system trust store; never copy
tls/lan-ca.key to clients.

AICC source URL:
https://$host
EOF

chmod 600 "$private_key"
chmod 644 "$output_dir/public/.well-known/did.json" \
  "$output_dir/config/config.json" "$output_dir/config/store_layout.json" \
  "$output_dir/config/cyfs-gateway.yaml" "$output_dir/systemd/"* \
  "$output_dir/BUNDLE-README.txt"
if [[ "$tls_mode" == 'lan-ca' ]]; then
  chmod 600 "$output_dir/tls/lan-ca.key" "$output_dir/tls/privkey.pem"
  chmod 644 "$output_dir/tls/lan-ca.crt" "$output_dir/tls/fullchain.pem"
fi

printf 'created standalone cloud bundle: %s\n' "$output_dir"
printf 'DID document: https://%s/.well-known/did.json\n' "$host"
printf 'AICC source root: https://%s\n' "$host"
printf 'AICC snapshot: https://%s/aicc/stable/snapshot.jwt\n' "$host"
