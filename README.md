# Provider Metadata Cloud

这是一个独立的 AICC `provider driver metadata` 发布工程。管理员只维护 `inbox/` 中的一组 JSON；发布器负责校验、分配修订号、生成 manifest/index、写入 NDN NamedStore，并为语义路径签发 PathObject。cyfs-gateway 只读取发布结果并提供 HTTPS 服务。

当前不包含 metadata 编辑器，也不要求修改 BuckyOS 或 cyfs-gateway 源码。

## 文档入口

- Ubuntu 虚拟机首次部署和日常发布：[docs/ubuntu-deployment.md](docs/ubuntu-deployment.md)
- 架构、身份与故障恢复：[docs/architecture.md](docs/architecture.md)
- 输入和发布协议：[docs/protocol.md](docs/protocol.md)
- 可复制的部署模板：[deploy/](deploy/)
- 最小 metadata 示例：[examples/inbox/example-provider.json](examples/inbox/example-provider.json)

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
