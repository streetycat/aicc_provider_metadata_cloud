# 发布身份

config_feed 快照使用 Ed25519 JWT。配置项：

- `publisher`：发布者 DID；
- `signing_kid`：客户端信任表中的完整 key ID；
- `signing_key_path`：对应 Ed25519 PEM 私钥；
- `channel`：默认 `stable`。

客户端按 `system/publisher_trust` 中的 JWK 验签，并要求 JWT 的 publisher 与该 key 所属 DID 一致。旧版 Zone `keyScope.zone:publish`/PathObject 机制不再是 AICC 云更新的信任根。

私钥权限应为 0600。轮换遵循“先分发新公钥，再发布新签名，最后撤销旧公钥”的顺序。
