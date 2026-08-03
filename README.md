# Provider Metadata Cloud

这是一个独立的 AICC `provider driver metadata` 发布工程。管理员只维护 `inbox/` 中的一组 JSON；发布器负责校验、分配修订号、生成 manifest/index、写入 NDN NamedStore，并为语义路径签发 PathObject。cyfs-gateway 只读取发布结果并提供 HTTPS 服务。

当前不包含 metadata 编辑器，也不要求修改 BuckyOS 或 cyfs-gateway 源码。

## 文档入口

- Ubuntu 公网正式部署与日常发布：[docs/ubuntu-deployment.md](docs/ubuntu-deployment.md)
- Ubuntu 局域网虚拟机测试：[docs/lan-vm-testing.md](docs/lan-vm-testing.md)
- 推荐的独立 `did:web` cloud 部署与运营交接：[docs/standalone-did-web-deployment.md](docs/standalone-did-web-deployment.md)
- NDN 发布密钥生成与 Zone Document 登记：[docs/publishing-identity.md](docs/publishing-identity.md)
- 架构、身份与故障恢复：[docs/architecture.md](docs/architecture.md)
- 输入和发布协议：[docs/protocol.md](docs/protocol.md)
- 可复制的部署模板：[deploy/](deploy/)
- 当前 OpenAI metadata 示例：[examples/inbox/openai.json](examples/inbox/openai.json)
- 可独立复制使用的初始化工具：[tools/](tools/)

## 日常命令

```bash
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json validate

sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json publish --dry-run

sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json publish

sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json status
```

`inbox/` 是完整集合，不是增量目录。缺少已有 provider 文件代表删除，发布器会拒绝，必须人工确认后增加 `--allow-delete`。

## 开发验证

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```
