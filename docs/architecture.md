# 架构与数据安全

## 请求链路

```text
metadata JSON -> inbox -> provider-metadata-cloud -> public + named-store
                                                     |
AICC <- HTTPS / PathObject <- cyfs-gateway cyfs-dir -+
```

发布器是 `public/`、`.cyobj` 和 NamedStore 的唯一写入者。cyfs-gateway 使用同一 `semantic_root` 和 `store_layout.json`，但必须配置 `scan_interval_secs: 0`，只提供网络读取。

这条限制很重要：如果 gateway 也扫描，它可能用不同的 host/密钥重建 sidecar。发布器随后可能认为文件未变化而复用错误 sidecar。关闭 gateway 扫描后，manifest/index 中的 ObjectId 全部直接取自发布器刚生成的 FileObject sidecar，因此不会出现“发布器 ObjectId”和“服务端 ObjectId”两套结果。

## host、DNS 与三类身份

`host` 不是为了把请求路由到 IP；DNS 已经负责路由。发布器把 `host + path + target ObjectId + 有效期` 写入并签名为 PathObject。AICC 按实际 HTTP host 解析 Zone Document，检查 `kid` 具有 `zone:publish` scope，再校验签名、host、path 和对象内容。

因此 DNS 指向正确 IP 只是第一步。请求域名、发布器配置的 `host`、TLS 证书 SAN、AICC 配置的 URL，以及 Zone Document 对应的名字必须完全一致。

三类身份分别是：

1. NDN 发布身份：Ed25519 私钥只由发布器读取，用于 PathObject；对应 `kid` 必须登记在 Zone Document 并具备 `zone:publish`。
2. HTTPS 身份：正式环境由 cyfs-gateway 通过 ACME 自动申请和续期可信 TLS 证书。局域网测试不需要 ACME 邮箱，可改用自建 CA，但必须把 CA 导入 AICC 客户端信任库；当前 AICC metadata updater 不接受 HTTP source URL。
3. Linux 身份：发布器和 gateway 以无登录的 `provider-metadata` 用户运行。systemd 限制 gateway 对 `public/` 和配置目录只读，并显式屏蔽 NDN 发布私钥路径。

当 cloud 使用独立 hostname 时，可以把第一类身份实现为静态 `did:web` Zone Document：同一个 cyfs-gateway 从 `public/.well-known/did.json` 提供公钥和 `zone:publish` 授权。该 hostname 必须位于 AICC 的 BuckyOS Zone 命名空间之外；否则 Zone resolver 的权威结果会阻止独立 `did:web` 回退。它不需要 BuckyOS 用户、设备、OOD、SN 或激活。生成与安装由 `tools/` 下的独立运营脚本完成，不进入正式 Rust 二进制。

NDN 私钥不要提交到 Git、放进 inbox，或交给未来的 metadata 编辑器。metadata 是公开内容，JSON 不得包含 API token、账号口令或其他秘密。

## 持久目录

```text
/etc/provider-metadata-cloud/
  config.json                 发布器配置
  cyfs-gateway.yaml           gateway 配置
  store_layout.json           NamedStore 布局
  zone-publish.pem            NDN 发布私钥
  tls/                        可选的局域网测试证书和私钥

/var/lib/provider-metadata-cloud/
  inbox/                      管理员维护的完整输入集合
  public/                     发布树与 .cyobj sidecar
  named-store/                NDN 对象和 chunk
  state/                      发布状态和互斥锁
  gateway-runtime/            gateway 日志、ACME 证书和独立运行数据
```

provider 文件和 manifest 是不可变文件，`index.json` 是唯一可变入口。发布顺序是 provider、manifest、最后原子替换 index；中断不会暴露半次发布。

## 备份与恢复

同时备份 `/etc/provider-metadata-cloud` 和 `/var/lib/provider-metadata-cloud`。恢复时必须保持 host、发布私钥和 `kid` 一致，然后先执行一次 `publish`，再启动 gateway。不要手工修改 `public/` 或 `.cyobj`。

若发布锁残留，先确认锁文件中的 PID 已不存在，再删除 `/var/lib/provider-metadata-cloud/state/publish.lock`。如果只丢失 NamedStore，最稳妥的处理是从备份恢复整个数据目录；直接重发未变化文件不一定会重建已有 sidecar。
