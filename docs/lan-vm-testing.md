# 局域网虚拟机测试

新协议仍要求订阅 URL 使用 HTTP 或 HTTPS；生产环境应使用可信 HTTPS。测试可在客户端信任自建 CA 后使用局域网域名，也可通过 `etc/config_feed/local.json` 配置本机 HTTP 源。

1. 用 `init` 创建源目录，publisher 使用测试 DID，kid 使用完整形式（如 `did:web:test.example#feed-1`）。
2. 复制 AICC `driver_metadata`，运行 `lock`、`validate`、`publish`。
3. 确认 `<source>/aicc/stable/snapshot.jwt` 和快照列出的 item 可 GET。
4. 在测试 Zone 的 `etc/config_feed/local.json` 中加入 publisher JWK/trust 和 source 根 URL。
5. 调用 AICC `metadata_feed.check_now`，检查发布者、快照 iat 和 60 个当前 metadata item。

测试结束删除本地 trust/source 覆盖，避免测试发布者长期留在节点上。
