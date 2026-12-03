# Provider Metadata Cloud

这是 AICC `config_feed` 元数据源的独立发布工程，协议与 BuckyOS `config_feed` 客户端对齐。管理员维护 `inbox/` 下的五类 AICC metadata；发布器维护每项 `iat`，生成 JCS item、Ed25519 签名的 `snapshot.jwt`，并让 cyfs-gateway 通过 HTTPS 提供普通文件。

客户端订阅源根 URL（例如 `https://aimeta.example.com`），实际入口为 `/aicc/stable/snapshot.jwt`。发布者 DID、公钥和信任值由客户端的 `system/publisher_trust` 管理。

## 文档

- 协议、目录和发布流程：[docs/protocol.md](docs/protocol.md)
- 豆包 Agent Plan 发布测试示例：[examples/inbox/](examples/inbox/)
- 架构与恢复：[docs/architecture.md](docs/architecture.md)
- Ubuntu 部署：[docs/ubuntu-deployment.md](docs/ubuntu-deployment.md)
- 部署模板：[deploy/](deploy/)

## 初始化

```bash
provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json init \
  --host aimeta.example.com \
  --publisher did:web:example.com \
  --signing-key-path /etc/provider-metadata-cloud/feed.pem \
  --signing-kid 'did:web:example.com#feed-1'
```

`init` 创建与 AICC 客户端相同的 `feed.layout.json` 和五个内容目录。可将 BuckyOS `src/frame/aicc/driver_metadata/` 作为起点。

## 日常发布

```bash
provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json lock
provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json validate
provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json publish --dry-run
provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json publish
provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json status
```

`inbox/` 是完整集合。缺少已发布 item 表示删除，必须增加 `--allow-delete`。即使内容不变，也应在快照过期前再次 `publish`；此时结果为 `renewed`，item 的 `iat` 保持不变。

## 开发验证

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```
