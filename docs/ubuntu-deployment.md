# Ubuntu 部署与发布操作手册

本文从一台空白 Ubuntu 24.04 LTS 开始。命令中的 `metadata.example-zone.com`、`#publish` 和服务器地址都必须替换成自己的值。建议先在测试域名完整演练一次。

## 0. 部署前准备

准备以下内容后再操作：

- 一台有固定公网 IP 的 Ubuntu 服务器，能够开放 TCP 80、443；
- 一个发布域名，例如 `metadata.example-zone.com`，A/AAAA 记录已经指向该服务器；
- 该域名能够作为 Zone DID 被 BuckyOS 名字系统解析；
- 一把专用 Ed25519 发布私钥，以及它在 Zone Document 中的 key id，例如 `#publish`；
- Zone Document 已包含对应公钥，并在 `keyScope` 的 `zone:publish` 中允许这个 key id；
- 一组已经准备好的 provider metadata JSON。

Zone 身份管理员应交付给服务器管理员三个值：精确域名、PEM 私钥文件、`kid`。推荐使用独立的 `#publish` 密钥，不要把 Zone 主私钥放到公网服务器。Zone Document 的含义应等价于：

```json
{
  "verificationMethod": [
    {
      "id": "#publish",
      "type": "Ed25519VerificationKey2020",
      "controller": "<该 Zone 的 DID>",
      "publicKeyJwk": {
        "kty": "OKP",
        "crv": "Ed25519",
        "x": "<发布公钥>"
      }
    }
  ],
  "keyScope": {
    "zone:publish": ["#publish"]
  }
}
```

这是结构说明，不要直接修改运行时缓存。必须通过该 Zone 现有的身份配置/签发流程更新并发布 Zone Document。私钥和文档公钥不匹配时，本地服务仍可能启动，但所有 AICC 客户端都会拒绝更新。

## 1. 安装系统软件

登录服务器后执行：

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libssl-dev cmake clang \
  git curl jq nginx certbot python3-certbot-nginx

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install stable
rustup default stable
```

只需编译机器安装 Rust；运行时不需要 Rust 工具链。

## 2. 获取工程并构建

将整个 `provider_metadata_cloud` 目录复制到服务器，例如 `/opt/src/provider_metadata_cloud`。它可以脱离 BuckyOS 仓库单独构建：

```bash
cd /opt/src/provider_metadata_cloud
cargo test
cargo build --release
```

第一次构建需要从 crates.io、GitHub 下载依赖，耗时可能较长。两条命令都成功后，二进制位于 `target/release/provider-metadata-cloud`。

## 3. 创建低权限运行用户

```bash
sudo useradd --system --home /var/lib/provider-metadata-cloud \
  --shell /usr/sbin/nologin provider-metadata

sudo install -d -o root -g provider-metadata -m 0750 \
  /etc/provider-metadata-cloud
sudo install -d -o provider-metadata -g provider-metadata -m 0750 \
  /var/lib/provider-metadata-cloud

sudo install -o root -g root -m 0755 \
  target/release/provider-metadata-cloud \
  /usr/local/bin/provider-metadata-cloud
```

若 `useradd` 提示用户已存在，可以继续下一步。

## 4. 安装 NDN 发布私钥

假设管理员安全传入的私钥临时位于 `/tmp/zone-publish.pem`：

```bash
sudo openssl pkey -in /tmp/zone-publish.pem -text_pub -noout
sudo install -o root -g provider-metadata -m 0640 \
  /tmp/zone-publish.pem /etc/provider-metadata-cloud/zone-publish.pem
shred -u /tmp/zone-publish.pem
```

第一条命令必须能显示 `ED25519 Public-Key`。`shred` 在部分云盘上不保证物理擦除，因此私钥应从受控的临时通道传输，并在传输端同步清理。

## 5. 初始化发布目录

先设置本次命令使用的两个变量：

```bash
export METADATA_HOST='metadata.example-zone.com'
export METADATA_KID='#publish'
```

初始化：

```bash
sudo /usr/local/bin/provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json \
  init \
  --host "$METADATA_HOST" \
  --data-dir /var/lib/provider-metadata-cloud \
  --signing-key-path /etc/provider-metadata-cloud/zone-publish.pem \
  --signing-kid "$METADATA_KID"

sudo chown -R provider-metadata:provider-metadata \
  /var/lib/provider-metadata-cloud
sudo chown root:provider-metadata \
  /etc/provider-metadata-cloud/config.json \
  /etc/provider-metadata-cloud/store_layout.json
sudo chmod 0640 \
  /etc/provider-metadata-cloud/config.json \
  /etc/provider-metadata-cloud/store_layout.json
```

检查配置，不应包含拼写错误：

```bash
sudo -u provider-metadata /usr/local/bin/provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json status
```

第一次输出 `initialized: false` 是正常的，表示尚未发布内容。

## 6. 第一次准备 metadata

每个 provider 一个文件，文件名必须与 JSON 内的 `provider_driver` 相同。例如先安装工程自带示例：

```bash
sudo install -o provider-metadata -g provider-metadata -m 0640 \
  examples/inbox/example-provider.json \
  /var/lib/provider-metadata-cloud/inbox/example-provider.json
```

正式使用时，把示例文件替换为自己的完整文件集合。推荐先上传到临时目录，确认齐全后再复制：

```bash
sudo install -o provider-metadata -g provider-metadata -m 0640 \
  /path/to/prepared/*.json /var/lib/provider-metadata-cloud/inbox/
```

发布前依次执行校验和预演：

```bash
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json validate

sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json publish --dry-run
```

仔细查看 `added`、`changed`、`removed`。第一次应只有 `added`。确认后正式发布：

```bash
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json publish
```

命令输出 `outcome: published` 后，再运行 `status`，确认 index、manifest 和每个 provider 的 revision 均正确。

## 7. 安装后台服务

在工程目录执行：

```bash
sudo install -o root -g root -m 0644 \
  deploy/systemd/provider-metadata-cloud.service \
  /etc/systemd/system/provider-metadata-cloud.service

sudo systemctl daemon-reload
sudo systemctl enable --now provider-metadata-cloud.service
sudo systemctl status provider-metadata-cloud.service --no-pager
```

状态必须是 `active (running)`。确认程序只在本机监听：

```bash
sudo ss -lntp | grep ':3200'
```

地址应为 `127.0.0.1:3200`，不能是 `0.0.0.0:3200`。

## 8. 配置 HTTPS

先确保安全组和防火墙允许 80、443，不要开放 3200。使用 Certbot 申请证书：

```bash
sudo systemctl stop nginx
sudo certbot certonly --standalone -d "$METADATA_HOST"
sudo systemctl start nginx
```

复制 Nginx 模板并替换域名：

```bash
sudo install -o root -g root -m 0644 \
  deploy/nginx/provider-metadata-cloud.conf \
  /etc/nginx/sites-available/provider-metadata-cloud.conf

sudo sed -i "s/metadata.example-zone.com/$METADATA_HOST/g" \
  /etc/nginx/sites-available/provider-metadata-cloud.conf

sudo ln -sfn /etc/nginx/sites-available/provider-metadata-cloud.conf \
  /etc/nginx/sites-enabled/provider-metadata-cloud.conf
sudo rm -f /etc/nginx/sites-enabled/default
sudo nginx -t
sudo systemctl reload nginx
```

确认公网入口和 NDN 头存在：

```bash
curl --fail --silent --show-error \
  -D /tmp/provider-metadata-headers \
  -o /tmp/provider-metadata-index.json \
  "https://$METADATA_HOST/aicc/driver-metadata/index.json"

jq . /tmp/provider-metadata-index.json
grep -i '^cyfs-path-obj:' /tmp/provider-metadata-headers
```

三条命令都成功才表示 HTTPS 和 NDN 服务端链路完整。此处只能确认签名头存在；真正的 Zone Document、公钥权限和签名验证由 AICC 完成。

## 9. 让 AICC 使用该发布源

在目标 BuckyOS Zone 的 `services/aicc/settings` 顶层加入以下字段，保留原有 provider 配置：

```json
{
  "driver_metadata_update": {
    "enabled": true,
    "source_url": "https://metadata.example-zone.com/aicc/driver-metadata/index.json",
    "interval_secs": 3600
  }
}
```

可以使用 Control Panel 对 AICC settings 的管理入口；如果当前版本没有对应 UI，则使用具有 `services/aicc/settings` 写权限的管理员 session token 调 system-config。下面是局部更新示例：

```bash
export ZONE_GATEWAY='https://your-zone.example.com'
read -rsp 'Admin session token: ' SESSION_TOKEN; echo

PATCH_VALUE=$(jq -nc --arg url "https://$METADATA_HOST/aicc/driver-metadata/index.json" \
  '{enabled:true,source_url:$url,interval_secs:3600}')

jq -nc --arg value "$PATCH_VALUE" --arg token "$SESSION_TOKEN" \
  '{method:"sys_config_set_by_json_path",params:{key:"services/aicc/settings",json_path:"/driver_metadata_update",value:$value},sys:[3003,$token,"metadata-source-update"]}' \
  | curl --fail-with-body -sS -H 'content-type: application/json' \
      --data-binary @- "$ZONE_GATEWAY/kapi/system_config"

jq -nc --arg token "$SESSION_TOKEN" \
  '{method:"service.reload_settings",params:{},sys:[3004,$token,"metadata-source-reload"]}' \
  | curl --fail-with-body -sS -H 'content-type: application/json' \
      --data-binary @- "$ZONE_GATEWAY/kapi/aicc"

unset SESSION_TOKEN PATCH_VALUE
```

`service.reload_settings` 成功代表 AICC 已接受配置并尝试激活可用 metadata。随后查看 AICC 日志，不能出现以下错误：Zone Document 无法解析、`kid` 不存在、`kid` 无 `zone:publish` 权限、PathObject 签名失败、host/path/ObjId 不匹配。

## 10. 日常发布

每次都按以下顺序操作：

1. 备份当前 inbox：`sudo cp -a /var/lib/provider-metadata-cloud/inbox "/var/lib/provider-metadata-cloud/inbox.backup-$(date +%F-%H%M%S)"`。
2. 将本次完整 JSON 集合放入 inbox。
3. 运行 `validate`。
4. 运行 `publish --dry-run` 并人工检查差异。
5. 无删除时运行 `publish`。
6. 有删除时再次确认文件确实要下架，再运行 `publish --allow-delete`。
7. 运行 `status`，再用公网 `curl` 检查 index。

发布成功不需要重启 NDN 服务；后台扫描器会发现新文件，发布命令本身也已经完成对象化。

## 11. 可选的定时自动发布

确认人工流程稳定后再启用。自动任务每五分钟检查一次；没有变化不会产生新版本，检测到删除时会安全失败：

```bash
sudo install -o root -g root -m 0644 \
  deploy/systemd/provider-metadata-publish.service \
  deploy/systemd/provider-metadata-publish.timer \
  /etc/systemd/system/

sudo systemctl daemon-reload
sudo systemctl enable --now provider-metadata-publish.timer
systemctl list-timers provider-metadata-publish.timer
```

查看最近一次自动发布：

```bash
sudo systemctl status provider-metadata-publish.service --no-pager
sudo journalctl -u provider-metadata-publish.service -n 100 --no-pager
```

停用自动发布：

```bash
sudo systemctl disable --now provider-metadata-publish.timer
```

## 12. 升级、备份和排障

升级程序前先备份：

```bash
sudo systemctl stop provider-metadata-cloud.service
sudo tar -C / -czf "/root/provider-metadata-backup-$(date +%F-%H%M%S).tar.gz" \
  etc/provider-metadata-cloud var/lib/provider-metadata-cloud
```

在工程新版本中运行 `cargo test` 和 `cargo build --release`，然后替换二进制并启动：

```bash
sudo install -o root -g root -m 0755 \
  target/release/provider-metadata-cloud \
  /usr/local/bin/provider-metadata-cloud
sudo systemctl start provider-metadata-cloud.service
sudo systemctl status provider-metadata-cloud.service --no-pager
```

常用排障命令：

```bash
sudo journalctl -u provider-metadata-cloud.service -n 200 --no-pager
sudo nginx -t
sudo tail -n 100 /var/log/nginx/error.log
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json status
```

典型问题：

- `publishing would remove providers`：inbox 少了线上已有文件；恢复文件，或人工确认后使用 `--allow-delete`。
- `provider_driver does not match filename`：修改文件名或 JSON 内字段，使两者完全一致。
- `NDN sidecar is unsigned`：私钥或 store 配置错误；检查服务日志和私钥权限，不要手工伪造 `.cyobj`。
- 公网 502：NDN 服务未启动，或 Nginx 的本地端口与 `listen_port` 不一致。
- curl 成功但 AICC 拒绝：优先检查精确 host 对应的 Zone Document、`kid` 公钥和 `zone:publish` scope，而不是 TLS 证书。
- AICC 未立即变化：执行 `service.reload_settings`，并确认 AICC settings 中 `enabled` 为 true、URL 是 HTTPS 且路径精确为 `/aicc/driver-metadata/index.json`。
