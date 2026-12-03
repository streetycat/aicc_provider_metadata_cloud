# Ubuntu 部署与发布

## 准备

安装 `provider-metadata-cloud` 与 cyfs-gateway，创建用户 `provider-metadata`，并准备：

- `/etc/provider-metadata-cloud/config.json`：参照 `deploy/config.example.json`；
- Ed25519 PEM 私钥；
- 与私钥公钥匹配的完整 `signing_kid` 和 `publisher` DID；
- `/var/lib/provider-metadata-cloud/inbox/`：AICC `driver_metadata` 源树。

首次可用 `init` 生成目录和布局：

```bash
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json init \
  --host aimeta.example.com \
  --data-dir /var/lib/provider-metadata-cloud \
  --signing-key-path /etc/provider-metadata-cloud/feed.pem \
  --signing-kid 'did:web:example.com#feed-1' \
  --publisher did:web:example.com
```

把 `src/frame/aicc/driver_metadata/` 的五个目录、`feed.layout.json` 和 `feed.lock.json` 同步到 inbox。若自行修改内容，运行 `lock` 更新锁文件。

## 发布

```bash
sudo -u provider-metadata provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json lock
sudo -u provider-metadata provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json validate
sudo -u provider-metadata provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json publish --dry-run
sudo -u provider-metadata provider-metadata-cloud --config /etc/provider-metadata-cloud/config.json publish
```

自动定时任务只应执行 `validate` 和 `publish`，不应自动执行 `lock`，否则未经复核的内容变化会获得新 `iat`。快照默认 30 天过期，应在过期前续签。

## HTTPS 与验收

客户端的 source 配置为 `https://aimeta.example.com`。源站必须提供可信 HTTPS，并能读取：

```bash
curl -fsS https://aimeta.example.com/aicc/stable/snapshot.jwt
```

从 JWT payload 取一个 `items[].path`，再检查 `https://aimeta.example.com/aicc/<path>`。最后在 BuckyOS 的配置订阅页面触发立即检查，确认结果为 `accepted` 或 `unchanged`，publisher DID、channel 和 item 数量正确。

cyfs-gateway 使用当前 `publish_dir` 作为 semantic root。本工程把小文件补齐到 12 KiB，并生成 `.cyobj`，以满足 local-link；协议对象 ID按 JSON/JWT 语义计算，不包含尾随空白。
