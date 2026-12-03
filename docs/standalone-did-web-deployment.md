# 独立 did:web 源站

推荐为 cloud 使用独立 `did:web` 发布者。DID 文档公开 Ed25519 公钥，但 AICC 客户端实际从管理员维护的 `system/publisher_trust` 读取固定 JWK，不会在更新过程中动态解析 DID。

生成密钥后，将公钥 JWK 以完整 kid（`did:web:<host>#feed-1`）加入客户端信任表，并为 namespace `aicc` 配置非负 trust。私钥仅保存在源站，权限 0600。

配置示例见 `deploy/config.example.json`；bundle 工具会写入 `publisher`、完整 `signing_kid`、`stable` channel 和 30 天有效期。客户端订阅根 URL `https://<host>`，不是旧版 index 路径。

密钥轮换：先把新 JWK 加入所有客户端信任表，再切换 cloud 配置并发布；确认客户端接收后撤销旧 key。泄露时立即降低旧 publisher/key 的 trust 并停止源站发布。
