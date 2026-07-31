# Ubuntu 虚拟机部署与发布手册

本文以 Ubuntu 24.04、虚拟机 IP `192.168.1.50`、域名 `metadata.example-zone.com` 为例。请逐处替换域名、IP、仓库地址和 `#publish`。第一轮建议只在局域网开放 443。

## 1. 部署前必须准备

- 虚拟机使用桥接网络或有可访问的端口转发，并固定 IP。
- 局域网 DNS 把 `metadata.example-zone.com` 指向虚拟机；临时测试也可在每台客户端的 hosts 文件加入 `192.168.1.50 metadata.example-zone.com`。
- 一把 Ed25519 发布私钥及 key id。对应公钥已登记到该 host 解析得到的 Zone Document，并在 `keyScope.zone:publish` 中授权。
- TLS 证书。局域网测试可按第 5 节生成本地 CA；AICC 所在机器必须信任该 CA。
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

生产服务器可改为复制 CI 构建并校验过的二进制；以下步骤适合首次虚拟机演练。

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

把 Zone 管理员交付的私钥安装到服务器。不要从聊天记录或 Git 复制生产私钥：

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
  --signing-kid '#publish'
```

检查 `/etc/provider-metadata-cloud/config.json` 中没有端口或 gateway 扫描配置；发布器只负责发布。

## 5. 为局域网测试生成 TLS 证书

正式公网部署应使用受信任 CA。局域网可创建一次测试 CA：

```bash
cd ~/aicc_provider_metadata_cloud
cp deploy/tls/openssl-san.example.cnf /tmp/provider-metadata-san.cnf
sed -i 's/metadata.example-zone.com/你的实际域名/g' /tmp/provider-metadata-san.cnf

openssl req -x509 -newkey rsa:3072 -nodes -days 3650 \
  -keyout /tmp/provider-metadata-lan-ca.key \
  -out /tmp/provider-metadata-lan-ca.crt \
  -subj '/CN=Provider Metadata LAN Test CA'

openssl req -newkey rsa:3072 -nodes \
  -keyout /tmp/provider-metadata-tls.key \
  -out /tmp/provider-metadata-tls.csr \
  -config /tmp/provider-metadata-san.cnf

openssl x509 -req -days 825 \
  -in /tmp/provider-metadata-tls.csr \
  -CA /tmp/provider-metadata-lan-ca.crt \
  -CAkey /tmp/provider-metadata-lan-ca.key \
  -CAcreateserial \
  -out /tmp/provider-metadata-tls.crt \
  -extfile /tmp/provider-metadata-san.cnf \
  -extensions req_ext

sudo install -o root -g provider-metadata -m 0640 /tmp/provider-metadata-tls.key /etc/provider-metadata-cloud/tls/privkey.pem
sudo install -o root -g provider-metadata -m 0644 /tmp/provider-metadata-tls.crt /etc/provider-metadata-cloud/tls/fullchain.pem
```

把 `/tmp/provider-metadata-lan-ca.crt` 安全复制到 AICC 客户端并导入“受信任的根证书颁发机构”。不要复制 CA 私钥。浏览器单独点击“继续访问”不等于系统或 AICC 已信任证书。

## 6. 安装 cyfs-gateway 配置和 systemd 服务

```bash
cd ~/aicc_provider_metadata_cloud
sudo cp deploy/cyfs-gateway/provider-metadata.yaml /etc/provider-metadata-cloud/cyfs-gateway.yaml
sudo sed -i 's/metadata.example-zone.com/你的实际域名/g' /etc/provider-metadata-cloud/cyfs-gateway.yaml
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

先不要启动 gateway，完成首次发布后再启动。

## 7. 放入 metadata 并首次发布

```bash
sudo cp ~/aicc_provider_metadata_cloud/examples/inbox/example-provider.json \
  /var/lib/provider-metadata-cloud/inbox/example-provider.json
sudo chown provider-metadata:provider-metadata \
  /var/lib/provider-metadata-cloud/inbox/example-provider.json
sudo chmod 0640 /var/lib/provider-metadata-cloud/inbox/example-provider.json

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

## 8. 启动服务并从另一台机器验证

```bash
sudo systemctl enable --now provider-metadata-gateway.service
sudo systemctl enable --now provider-metadata-publish.timer
sudo systemctl status provider-metadata-gateway.service --no-pager
sudo journalctl -u provider-metadata-gateway.service -n 100 --no-pager
sudo ss -lntp | grep ':443'
```

在另一台已配置 DNS/hosts 且信任测试 CA 的机器上：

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

- `connection refused`：检查 gateway 服务、443 监听、虚拟机网络模式和防火墙。
- TLS 错误：检查请求域名是否在证书 SAN 中，以及客户端是否真正信任测试 CA。
- 有 JSON、无 `cyfs-path-obj`：停止 gateway，重新确认它的扫描为 0；检查发布私钥、`kid` 和 `.cyobj`。
- AICC 报 host/path 签名不匹配：检查发布器 `host`、AICC URL、DNS 名和 TLS 域名是否逐字一致，不要用 IP URL 访问。
- AICC 报 unknown kid/scope：修正 Zone Document；DNS 记录不能替代 `zone:publish` 授权。
- `publish` 拒绝删除：这是保护机制；只有确认 inbox 是完整集合后才使用 `--allow-delete`。
- gateway 配置启动失败：运行 `journalctl -u provider-metadata-gateway.service`，重点检查 YAML 缩进、证书权限和两个绝对路径。
