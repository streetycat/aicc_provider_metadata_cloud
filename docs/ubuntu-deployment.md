# Ubuntu 公网部署与发布手册

本文只说明 Ubuntu 24.04 公网正式部署，示例域名为 `metadata.example-zone.com`。请逐处替换域名、ACME 邮箱、仓库地址和示例 key id `#provider-metadata-publish-2026`。上线前的内网演练另见[局域网虚拟机测试手册](lan-vm-testing.md)。

若 cloud 运营方控制独立域名，推荐先按[独立 did:web Cloud 部署](standalone-did-web-deployment.md)生成和安装运营 bundle。该方式不要求 cloud 激活 BuckyOS，长期常驻进程只有 cyfs-gateway；本手册保留用于手工部署、复用既有 Zone 或定制目录布局。

## 1. 部署前必须准备

- 一台具有固定公网 IPv4 或 IPv6 的 Ubuntu 服务器，云安全组和主机防火墙允许公网 TCP 443。
- 正式域名的 A/AAAA 记录已经指向服务器。不要保留指向不可达地址的 AAAA 记录。
- 一把 Ed25519 发布私钥及 key id。尚未准备时，先按[NDN 发布身份生成与登记](publishing-identity.md)生成密钥，并由 Zone 管理员将公钥登记到权威 Zone Document 的 `keyScope.zone:publish`。
- 一个用于 ACME/Let's Encrypt 到期通知的有效邮箱；cyfs-gateway 将通过 `tls-alpn-01` 自动申请和续期证书。
- 本工程 Git 地址，以及兼容 beta 2.2 的 cyfs-gateway。本文固定使用 BuckyOS 当前锁定的 gateway 提交 `c6325705cfbe2a453fd24ff2cb64d202b197cc62`；发布器的 `cyfs-ndn` 同步锁定为 `a0026f8c27efb0c4fc359ce39e9c658bc5cb00c3`。

只有 DNS、没有 Zone Document 授权时，浏览器或 curl 可能成功，但 AICC 的严格 NDN 验证一定失败。

## 2. 安装构建环境

```bash
sudo apt update
sudo apt install -y git curl build-essential pkg-config libssl-dev clang cmake protobuf-compiler openssl jq
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install stable
```

正式环境推荐复制 CI 构建、校验并留档的二进制。尚未建立 CI 时，可先按下一节在服务器构建。

## 3. 构建并安装两个程序

```bash
git clone <本工程Git地址> ~/aicc_provider_metadata_cloud
cd ~/aicc_provider_metadata_cloud
cargo test
cargo build --release
sudo install -m 0755 target/release/provider-metadata-cloud /usr/local/bin/provider-metadata-cloud

git clone https://github.com/buckyos/cyfs-gateway.git ~/cyfs-gateway
cd ~/cyfs-gateway
git checkout c6325705cfbe2a453fd24ff2cb64d202b197cc62
cd src
cargo build --release -p cyfs_gateway
sudo install -m 0755 target/release/cyfs_gateway /usr/local/bin/cyfs-gateway
```

确认命令可执行：

```bash
provider-metadata-cloud --help
cyfs-gateway --help
```

## 4. 创建用户、目录和发布配置

```bash
sudo useradd --system --home /var/lib/provider-metadata-cloud --shell /usr/sbin/nologin provider-metadata
sudo install -d -o provider-metadata -g provider-metadata -m 0750 /var/lib/provider-metadata-cloud
sudo install -d -o provider-metadata -g provider-metadata -m 0750 /var/lib/provider-metadata-cloud/gateway-runtime
sudo install -d -o root -g provider-metadata -m 0750 /etc/provider-metadata-cloud
sudo install -d -o root -g provider-metadata -m 0750 /etc/provider-metadata-cloud/tls
```

把安全生成的私钥安装到服务器。不要从聊天记录或 Git 复制生产私钥：

```bash
sudo install -o root -g provider-metadata -m 0640 /安全位置/zone-publish.pem /etc/provider-metadata-cloud/zone-publish.pem
```

初始化会创建 inbox、public、state、NamedStore 和 `store_layout.json`：

```bash
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json init \
  --host metadata.example-zone.com \
  --data-dir /var/lib/provider-metadata-cloud \
  --signing-key-path /etc/provider-metadata-cloud/zone-publish.pem \
  --signing-kid '#provider-metadata-publish-2026'
```

检查 `/etc/provider-metadata-cloud/config.json` 中没有端口或 gateway 扫描配置；发布器只负责发布。

## 5. 检查公网 DNS 和网络

在启动 gateway 前，从服务器和外部网络分别确认正式域名解析到这台服务器：

```bash
getent ahosts metadata.example-zone.com
sudo ss -lntp | grep ':443' || true
sudo ufw allow 443/tcp
```

443 必须没有被 Nginx、Apache 或其他进程占用。还要在云平台安全组中开放 TCP 443。`tls-alpn-01` 的证书挑战也使用 443，不需要为了本服务安装 Nginx 或开放 80。

## 6. 安装 cyfs-gateway 配置和 systemd 服务

```bash
cd ~/aicc_provider_metadata_cloud
sudo cp deploy/cyfs-gateway/provider-metadata.yaml /etc/provider-metadata-cloud/cyfs-gateway.yaml
sudo sed -i 's/metadata.example-zone.com/你的实际域名/g' /etc/provider-metadata-cloud/cyfs-gateway.yaml
sudo sed -i 's/admin@example-zone.com/你的ACME通知邮箱/g' /etc/provider-metadata-cloud/cyfs-gateway.yaml
sudo chown root:provider-metadata /etc/provider-metadata-cloud/cyfs-gateway.yaml
sudo chmod 0640 /etc/provider-metadata-cloud/cyfs-gateway.yaml

sudo cp deploy/systemd/provider-metadata-gateway.service /etc/systemd/system/
sudo cp deploy/systemd/provider-metadata-publish.service /etc/systemd/system/
sudo cp deploy/systemd/provider-metadata-publish.timer /etc/systemd/system/
sudo systemctl daemon-reload
```

必须确认 gateway 配置同时满足：

- `semantic_root` 是 `/var/lib/provider-metadata-cloud/public`；
- `named_store_config_path` 与发布器生成的位置相同；
- `scan_interval_secs: 0`；
- 没有 `signing_key_path` 和 `signing_kid`。
- `acme.account` 是有效邮箱，证书条目使用正式域名和 `tls-alpn-01`。

先不要启动 gateway，完成首次发布后再启动。

## 7. 放入 metadata 并首次发布

```bash
sudo cp ~/aicc_provider_metadata_cloud/examples/inbox/openai.json \
  /var/lib/provider-metadata-cloud/inbox/openai.json
sudo chown provider-metadata:provider-metadata \
  /var/lib/provider-metadata-cloud/inbox/openai.json
sudo chmod 0640 /var/lib/provider-metadata-cloud/inbox/openai.json

sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json validate
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json publish --dry-run
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json publish
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json status
```

`publish` 应输出 `outcome: published`。确认 sidecar 和索引存在：

```bash
sudo -u provider-metadata test -f /var/lib/provider-metadata-cloud/public/aicc/driver-metadata/index.json
sudo -u provider-metadata test -f /var/lib/provider-metadata-cloud/public/aicc/driver-metadata/index.json.cyobj
```

## 8. 启动服务并从公网验证

```bash
sudo systemctl enable --now provider-metadata-gateway.service
sudo systemctl enable --now provider-metadata-publish.timer
sudo systemctl status provider-metadata-gateway.service --no-pager
sudo journalctl -u provider-metadata-gateway.service -n 100 --no-pager
sudo ss -lntp | grep ':443'
```

首次启动时 gateway 会完成 ACME 挑战并保存证书。从服务器外部网络执行：

```bash
curl -fsv https://metadata.example-zone.com/aicc/driver-metadata/index.json -o /tmp/index.json
jq . /tmp/index.json
curl -fsSI https://metadata.example-zone.com/aicc/driver-metadata/index.json
```

响应头必须包含 `cyfs-path-obj` 和 `cyfs-obj-id`。如果 JSON 能下载但缺少 `cyfs-path-obj`，不要继续接入 AICC：通常是 sidecar 不是发布器生成、发布私钥错误，或 public 目录被手工修改。

最后把 AICC metadata URL 设置为：

```text
https://metadata.example-zone.com/aicc/driver-metadata/index.json
```

## 9. 日常发布流程

1. 在临时目录准备完整的 `<provider_driver>.json` 集合。
2. 复制到 `/var/lib/provider-metadata-cloud/inbox/`，并设置 owner 为 `provider-metadata`、权限为 `0640`。
3. 运行 `validate`。
4. 运行 `publish --dry-run`，人工核对 added/changed/removed。
5. 运行 `publish`；若确实要下架 provider，复核后使用 `publish --allow-delete`。
6. 运行 `status`，再用 curl 检查 index 和两个 `cyfs-*` 响应头。

定时器每五分钟执行普通 `publish`。它不会自动批准删除。人工触发定时任务可运行：

```bash
sudo systemctl start provider-metadata-publish.service
sudo journalctl -u provider-metadata-publish.service -n 100 --no-pager
```

gateway 不需要因 metadata 更新而重启，它会在下一次请求读取新的 index sidecar。

## 10. 常见故障

- `connection refused`：检查 gateway 服务、443 监听、云安全组、主机防火墙和公网路由。
- ACME/TLS 错误：检查 A/AAAA、443 是否公网可达、域名是否被其他服务占用，以及 `acme.account` 和 gateway 日志。
- 有 JSON、无 `cyfs-path-obj`：停止 gateway，重新确认它的扫描为 0；检查发布私钥、`kid` 和 `.cyobj`。
- AICC 报 host/path 签名不匹配：检查发布器 `host`、AICC URL、DNS 名和 TLS 域名是否逐字一致，不要用 IP URL 访问。
- AICC 报 unknown kid/scope：修正 Zone Document；DNS 记录不能替代 `zone:publish` 授权。
- `publish` 拒绝删除：这是保护机制；只有确认 inbox 是完整集合后才使用 `--allow-delete`。
- gateway 配置启动失败：运行 `journalctl -u provider-metadata-gateway.service`，重点检查 YAML 缩进、证书权限和两个绝对路径。
