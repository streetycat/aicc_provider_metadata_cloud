# Provider Metadata Cloud

这是一个独立的 AICC `provider driver metadata` 发布工程。管理员只维护 `inbox/` 中的一组 JSON，发布器负责校验、分配修订号、生成 manifest/index、创建 NDN 对象与 PathObject 签名；内置 NDN HTTP 服务负责对外读取，Nginx 负责 HTTPS。

当前不包含 metadata 编辑器，也不依赖 BuckyOS 主工程的构建或运行环境。

## 入口

- 从空白 Ubuntu 到第一次正式发布：[docs/ubuntu-deployment.md](docs/ubuntu-deployment.md)
- 架构、目录和故障恢复：[docs/architecture.md](docs/architecture.md)
- 输入及发布协议：[docs/protocol.md](docs/protocol.md)
- 可直接复制的部署文件：[deploy/](deploy/)
- 合法的最小 metadata 示例：[examples/inbox/example-provider.json](examples/inbox/example-provider.json)

## 管理员日常命令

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

`inbox/` 表示本次发布后应存在的完整 provider 集合，不是增量目录。缺少已有文件代表删除，因此发布器会拒绝，必须人工复核后增加 `--allow-delete`。

## 开发验证

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```
