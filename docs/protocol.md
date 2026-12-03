# AICC config_feed 发布协议

本工程实现 BuckyOS AICC 当前使用的 `config_feed` 协议。旧的 `driver-metadata/index.json`、manifest、tombstone、`revision_seq` 和沿 PathObject 下载的协议已经移除。

## 源目录

`inbox/feed.layout.json` 定义 namespace `aicc` 和五种 item：

| kind | 目录 | ID 字段 | 后缀 |
| --- | --- | --- | --- |
| `model_driver` | `models/` | `model_driver_id` | `.model.json` |
| `provider_rules` | `providers/` | `provider_profile_id` | `.provider.json` |
| `provider_pricing` | `pricing/` | `provider_profile_id` | `.pricing.json` |
| `known_provider` | `known-providers/` | `catalog_id` | `.known-provider.json` |
| `logical_tree` | `logical-tree/` | `catalog_id` | `.logical-tree.json` |

每个文件顶层必须包含整数 `schema_version`。发布器按布局读取 ID；同一 `(kind,id)` 不得重复。`provider_pricing` 的 `preinstall: false` 只影响 AICC 二进制预装，仍会正常云发布。

## 锁文件与时间

`lock` 生成 `inbox/feed.lock.json`。每条记录包含 `kind`、`id`、内容对象 ID和 `iat`：

- 内容没变，保留原 `iat`；
- 新增或内容改变，使用当前 Unix 秒，并严格大于该项旧值；
- 删除的项从锁文件移除。

`validate` 和 `publish` 都拒绝缺失或过期的锁文件。客户端以 item 的 `iat` 进行覆盖选择；它不是全局修订号。

## 发布树

```text
<publish_dir>/
  aicc/
    stable/snapshot.jwt
    items/<item ObjId 的 64 位 hash>.json
```

item 是 `{namespace, kind, id, iat, schema_version, content}` 的 JCS 形式，Named Object 类型为 `cfgitem`。item 文件内容寻址，写入后不可修改。

快照列出每项的 header、`obj_id` 和相对 `/aicc/` 的路径。快照 claims 的 Named Object 类型为 `cfgfeed`，JWT 使用 EdDSA，并包含完整 `kid`、`publisher` DID、namespace、channel、`iat`、`exp` 和 items。

客户端先 GET `<source>/aicc/<channel>/snapshot.jwt`，校验信任表公钥、发布者 DID、namespace/channel、时钟和防回退规则；随后 GET `<source>/aicc/<entry.path>`，重新计算 ObjId，并确认 item header 与快照一致。HTTP 不携带凭据，普通静态 HTTPS/CDN 也能承载协议。

## 原子性与保留

发布器先写所有不可变 item，再原子替换 `snapshot.jwt`。内容未变化时重新发布只更新快照 `iat/exp`，item 的 `iat` 和 ObjId 不变。旧 item 至少应从最后一次在线快照引用起保留 7 天；本工程不会自动删除内容寻址文件。

cyfs-gateway 的 local-link 模式仍需要 `.cyobj` sidecar，因此本工程在签名后执行 objectify；sidecar 不属于 config_feed 协议，也不参与客户端对象校验。

## 信任配置

发布私钥必须为 Ed25519 PEM。`publisher` 是 DID，`signing_kid` 必须与客户端 `system/publisher_trust` 中该 DID 的一个 JWK key ID 完全一致。订阅地址位于 `system/config_feed/sources`，值是源根 URL，不是快照 URL。
