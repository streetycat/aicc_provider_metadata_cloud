# 独立 did:web Cloud 部署

这是推荐的 cloud 部署方式。AICC 客户端可以继续使用 BuckyOS `dev` 环境的 `test.buckyos.io`，cloud 使用不属于该 Zone 命名空间的域名，例如局域网测试使用 `metadata-cloud.test`。cloud 不安装或激活 BuckyOS，不创建 BuckyOS 用户、设备或 OOD。

```text
AICC/BuckyOS VM                         Metadata cloud VM
test.buckyos.io                        metadata-cloud.test
完整 BuckyOS Zone                      独立 did:web 身份
                                       常驻进程只有 cyfs-gateway
```

cloud 通过 HTTPS 静态提供 `/.well-known/did.json`。AICC 的 NameClient 根据实际下载 host 读取该 Zone Document，取得 `#main_key`，检查其具有 `zone:publish`，再验证 PathObject。该身份不依赖 AICC 所在 Zone，也不需要 BNS/SN 发布。cloud host 不能等于 AICC Zone host，也不能是它的子域名；Zone resolver 对自身命名空间的 Missing 是权威结果，不会回退到独立 `did:web` 文档。

## 1. 准备域名和机器

示例：

- AICC 客户端域名：`test.buckyos.io`，保持原有解析；
- cloud 域名：`metadata-cloud.test`，解析到 cloud VM；
- cloud VM：Ubuntu 24.04，开放 TCP 443；
- 局域网测试使用本地 CA，公网使用 ACME。

不要把 `test.buckyos.io` 指向 cloud VM。否则 BuckyOS ZoneGateway 和 metadata gateway 会争用同一个名字，BuckyOS 的其它服务入口也可能被导向错误机器。

没有局域网 DNS 时，只在需要访问 cloud 的机器上添加：

```text
192.168.1.50 metadata-cloud.test
```

## 2. 取得独立工具

只需复制下面两个文件到运营管理员控制的 Ubuntu 机器，不需要复制 Rust 源码：

```text
tools/create-standalone-cloud-bundle.sh
tools/install-standalone-cloud-bundle.sh
```

这些工具不是 `provider-metadata-cloud` 二进制的一部分，没有 Cargo 依赖。生成工具只依赖 Bash、OpenSSL、`date`、`tail` 和 `tr`；安装工具另外使用 Ubuntu 自带的用户管理、`install` 和 systemd 命令。

密钥应在运营管理员控制的机器上生成。不要由开发人员代为生成生产私钥后通过聊天、邮件或 Git 交付。

## 3. 生成局域网测试 bundle

```bash
chmod +x create-standalone-cloud-bundle.sh install-standalone-cloud-bundle.sh

./create-standalone-cloud-bundle.sh \
  --host metadata-cloud.test \
  --aicc-zone-host test.buckyos.io \
  --output "$HOME/provider-metadata-cloud-bundle" \
  --tls-mode lan-ca
```

输出包含：

```text
provider-metadata-cloud-bundle/
  private/zone-publish.pem       did:web 与 PathObject 共用的 Ed25519 私钥
  public/.well-known/did.json    静态 Zone Document
  config/config.json             publisher 配置
  config/store_layout.json       NamedStore 布局
  config/cyfs-gateway.yaml       只读 cyfs-dir + HTTPS 配置
  systemd/                       gateway、oneshot publisher 和可选 timer
  tls/lan-ca.key                 仅由 CA 管理员保管
  tls/lan-ca.crt                 导入 AICC 客户端信任库
  tls/privkey.pem                cloud TLS 私钥
  tls/fullchain.pem              cloud TLS 证书
```

生成工具拒绝覆盖已有输出目录。重跑时必须换一个新目录，避免误删或悄悄替换发布身份。

## 4. 生成公网 ACME bundle

域名已经通过公网 DNS 指向 cloud、TCP 443 可达时执行：

```bash
./create-standalone-cloud-bundle.sh \
  --host metadata.example.com \
  --output "$HOME/provider-metadata-cloud-bundle" \
  --tls-mode acme \
  --acme-email admin@example.com
```

ACME 模式不生成 CA 或服务器证书，cyfs-gateway 首次启动时通过 `tls-alpn-01` 申请证书。`did:web` 的权威性依赖该域名和 HTTPS，因此 DNS、证书 SAN、DID host、publisher `host` 和 AICC URL 必须完全一致。

## 5. 在 cloud VM 安装 bundle

先通过运营方认可的安全介质把 bundle 和安装脚本放到 cloud VM。然后：

```bash
sudo ./install-standalone-cloud-bundle.sh \
  "$HOME/provider-metadata-cloud-bundle"
```

安装脚本会：

1. 验证 `zone-publish.pem` 是有效 Ed25519 私钥；
2. 验证私钥公钥与 `did.json` 完全匹配；
3. 创建无登录权限的 `provider-metadata` 系统用户；
4. 安装 `/etc/provider-metadata-cloud` 和 `/var/lib/provider-metadata-cloud`；
5. 安装 systemd unit 并执行 `daemon-reload`。

它不会安装二进制，不会 enable/start 服务，也不会修改 AICC/BuckyOS。运营管理员仍需审核并安装：

```text
/usr/local/bin/cyfs-gateway
/usr/local/bin/provider-metadata-cloud
```

## 6. 首次发布和启动

把完整的 provider JSON 集合放入：

```text
/var/lib/provider-metadata-cloud/inbox/
```

首次发布：

```bash
sudo systemctl start provider-metadata-publish.service
sudo systemctl status provider-metadata-publish.service --no-pager
```

启动唯一的长期服务：

```bash
sudo systemctl enable --now provider-metadata-gateway.service
sudo systemctl status provider-metadata-gateway.service --no-pager
```

需要自动检查 inbox 时才启用 timer：

```bash
sudo systemctl enable --now provider-metadata-publish.timer
```

如果希望完全人工发布，不启用 timer；每次修改 inbox 后只执行一次：

```bash
sudo systemctl start provider-metadata-publish.service
```

因此正常稳定运行时只有 cyfs-gateway 常驻，publisher 是按需执行的短任务。

## 7. 局域网 CA 和 AICC 配置

只把 bundle 中的 `tls/lan-ca.crt` 复制到 AICC 客户端。不要复制 `lan-ca.key`。

Ubuntu AICC 客户端：

```bash
sudo install -m 0644 lan-ca.crt \
  /usr/local/share/ca-certificates/provider-metadata-lan-ca.crt
sudo update-ca-certificates
```

AICC metadata source URL：

```text
https://metadata-cloud.test/aicc/driver-metadata/index.json
```

重启使用系统 CA 的 AICC 服务后再验收。不能使用 `curl -k` 代替 CA 安装。

## 8. 验收

```bash
curl -fsS https://metadata-cloud.test/.well-known/did.json
curl -fsS https://metadata-cloud.test/aicc/driver-metadata/index.json
curl -fsSI https://metadata-cloud.test/aicc/driver-metadata/index.json
```

应确认：

- `did.json` 的 `id` 是 `did:web:metadata-cloud.test`；
- `keyScope.zone:publish` 包含 `#main_key`；
- index 响应包含 `cyfs-path-obj` 和 `cyfs-obj-id`；
- AICC 完成严格 NDN 下载，而不只是 curl 成功。

## 9. 运营交接边界

可交给运营管理员：

- 两个独立工具；
- 本文档；
- 经过审核的二进制和 systemd 模板；
- provider metadata 初始文件。

不应由开发方预先生成并长期保管运营方的 `zone-publish.pem`、TLS 私钥或 CA 私钥。运营方可替换 systemd、证书或目录布局，只要保持下载 host、静态 DID Document、PathObject key/kid 和 gateway 发布内容一致。
