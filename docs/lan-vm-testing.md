# Ubuntu 局域网虚拟机测试手册

本文仅说明局域网测试相对[公网正式部署手册](ubuntu-deployment.md)的差异。推荐让 cloud 使用独立 `did:web` 身份，完整步骤见[独立 did:web Cloud 部署](standalone-did-web-deployment.md)。发布器、NDN 对象格式、PathObject 签名、NamedStore、cyfs-gateway `cyfs-dir` 和 systemd 服务与正式环境完全相同，没有局域网专用实现。

局域网测试用于正式上线前验证部署操作和完整下载链路，不能替代公网 DNS、可信 TLS 证书、Zone Document 和外部可达性验收。

## 1. 先执行正式手册的公共步骤

先按正式手册完成以下内容：

- 第 2～4 节：安装环境、构建程序、创建身份与数据目录；
- 第 6～7 节：安装 gateway/systemd 配置并完成首次 metadata 发布；
- 第 9～10 节：日常发布和故障处理。

执行第 6 节时，先根据下文选择 TLS 方式并调整 `cyfs-gateway.yaml`，不要直接使用无法完成公网验证的 ACME 配置。使用本地 CA 时不需要 ACME 邮箱，也不需要 `acme:` 配置段。

当前 AICC 的 metadata updater 只接受 `https://<host>/aicc/driver-metadata/index.json`，明确拒绝 HTTP。即使只在局域网测试，也必须使用可信 HTTPS：可以使用正式证书，也可以使用已导入客户端系统信任库的本地 CA。cyfs-gateway 虽然能配置普通 HTTP 监听，但那只能用于 curl 诊断，不能完成 AICC 云更新验收。

## 2. 网络与域名差异

1. 虚拟机使用桥接网络或端口转发并固定内网 IP，例如 `192.168.1.50`。
2. 局域网 DNS 将测试域名指向该 IP；没有局域网 DNS 时，在每台测试客户端的 hosts 文件中添加：

   ```text
   192.168.1.50 metadata.example-zone.com
   ```

3. 防火墙只允许测试网段访问 443：

   ```bash
   sudo ufw allow from 192.168.1.0/24 to any port 443 proto tcp
   ```

4. 测试 URL 必须使用域名，不能改用 IP。发布器 `host`、AICC URL、TLS SAN 和 Zone Document 名字必须一致。

hosts 文件只能替代 DNS 到 IP 的路由，不能替代 Zone Document 中的 `zone:publish` 授权。

### 2.1 推荐：使用独立 cloud hostname

AICC 客户端执行 `uv run ./start.py --reinstall dev` 时使用 `test.buckyos.io`。不要让 cloud 也安装同一个 `dev` 环境：开发 seed 的 Owner、Zone 和设备身份是固定测试身份，两台机器会成为身份克隆。

cloud 应使用 `metadata-cloud.test` 等不属于 AICC Zone 命名空间的 hostname，并通过静态 `/.well-known/did.json` 建立独立 `did:web` 身份。不要使用 `metadata.test.buckyos.io` 这类 `test.buckyos.io` 的子域名；Zone resolver 会对它给出权威解析结果，不会回退到独立静态文档。cloud 不需要 BuckyOS、用户、设备、OOD 或激活流程；按[独立 did:web Cloud 部署](standalone-did-web-deployment.md)生成并安装 standalone bundle。正常运行时只有 cyfs-gateway 常驻。

### 2.2 保留方案：复用完全自控的测试 Zone

BuckyOS 的首次激活会生成 Owner、Boot、Device 和 Zone Document，由 Owner 主密钥签名，并在提交激活时通过 SN 发布 Zone Document；不需要在本工程中另行“创建 Zone”。激活后的公开 Zone JWT 保存在 `/opt/buckyos/etc/zone_document.jwt`，但 Owner 主私钥不会保存在这里。

对可随时重建的 beta 2.2 测试 Zone，可直接使用 `#main_key` 完成第一次端到端测试：

1. 确认 Zone Document 的 `keyScope` 为空或不存在；新建 Zone 默认如此。
2. 使用与 Zone `#main_key` 公钥匹配的 Owner 私钥作为发布器 `signing_key_path`。
3. 将 `signing_kid` 设为 `#main_key`。
4. `host` 必须使用该 Zone 的实际访问 hostname；hosts/DNS 也把同一 hostname 指向 metadata 虚拟机。

`uv run src/start.py --all` 创建的预置开发 Zone 会把测试 Owner 私钥留在 `~/buckycli/<zone-id>/user_private_key.pem`。例如默认 `dev` 组的 Zone 是 `test.buckyos.io`，私钥为 `~/buckycli/test.buckyos.io/user_private_key.pem`。只应把它用于一次性局域网环境。

通过网页完成的普通激活只展示并要求备份助记词，Owner 私钥由助记词派生且不会写入 `/opt/buckyos`。不要运行 `buckycli did genkey` 代替它；新生成的随机私钥与现有 `#main_key` 不匹配。当前没有现成 CLI 从激活助记词导出 PEM，优先使用上述预置开发 Zone 做本次测试。

一旦 Zone Document 中出现非空 `keyScope`，兼容回退就会关闭。若其中没有 `zone:publish`，AICC 会拒绝 `#main_key`。正式部署以及需要长期保留的测试 Zone 都应改用[独立发布密钥](publishing-identity.md)。

## 3. TLS 方式

优先使用与正式环境相同的域名和已有可信证书；这种情况下只需让局域网 DNS/hosts 指向虚拟机，并在 gateway 证书条目中配置证书文件。

如果测试域名无法通过公网 ACME 验证，可使用本地 CA：

```bash
cd ~/aicc_provider_metadata_cloud
cp deploy/tls/openssl-san.example.cnf /tmp/provider-metadata-san.cnf
sed -i 's/metadata.example-zone.com/你的测试域名/g' /tmp/provider-metadata-san.cnf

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

sudo install -o root -g provider-metadata -m 0640 \
  /tmp/provider-metadata-tls.key \
  /etc/provider-metadata-cloud/tls/privkey.pem
sudo install -o root -g provider-metadata -m 0644 \
  /tmp/provider-metadata-tls.crt \
  /etc/provider-metadata-cloud/tls/fullchain.pem
```

删除 `/etc/provider-metadata-cloud/cyfs-gateway.yaml` 顶层的 `acme:` 段，并把证书条目改为：

```yaml
hosts:
  - host: 你的测试域名
    cert_path: /etc/provider-metadata-cloud/tls/fullchain.pem
    key_path: /etc/provider-metadata-cloud/tls/privkey.pem
```

把 `/tmp/provider-metadata-lan-ca.crt` 导入每台 AICC 测试客户端的系统信任库。不要复制 CA 私钥；浏览器临时忽略证书错误不等于 AICC 已信任该 CA。

## 4. 启动与局域网验收

按正式手册第 8 节启动 gateway 和发布定时器，然后在另一台局域网机器执行：

```bash
curl -fsv https://metadata.example-zone.com/aicc/driver-metadata/index.json -o /tmp/index.json
jq . /tmp/index.json
curl -fsSI https://metadata.example-zone.com/aicc/driver-metadata/index.json
```

验收标准与正式环境相同：

- HTTPS 验证成功，不能使用 `-k` 跳过证书检查；
- index JSON 可解析；
- 响应头包含 `cyfs-path-obj` 和 `cyfs-obj-id`；
- AICC 能按 manifest ObjectId 下载并接受 provider metadata；
- 修改 inbox 后，定时或手工发布能更新 index，gateway 无需重启。

局域网验收通过后，正式上线仍需重新执行正式手册第 5、6、8 节，验证公网 DNS、ACME 证书和外部网络访问。
