# 输入与发布协议

## Inbox 规则

- 每个 provider 一个 UTF-8 JSON，文件名必须是 `<provider_driver>.json`。
- `provider_driver` 最长 64 字节，只允许小写字母、数字、`-`，且必须与文件名一致。
- 只读取 inbox 第一层的 `.json` 文件；其他文件和子目录被忽略。
- inbox 至少包含一个 provider，最多 1024 个；单文件最大 64 MiB。
- 发布后的 manifest 最大 1 MiB；同一 manifest 引用的全部 provider metadata 合计最大 512 MiB。
- JSON 拒绝未知字段，`format` 必须是 `buckyos.aicc.provider-driver-metadata`，`schema_version` 必须是 `2`。
- 输入中的 `revision_seq` 只是占位值；发布器依据历史自动赋值。
- inbox 是完整期望状态。删除文件等同于计划下架该 provider。

建议编辑流程是先在临时目录完成全部文件，再整体复制进 inbox，最后运行 `validate` 和 `publish --dry-run`。编辑器未来只需输出同样的文件集合，不需要理解 manifest 或 NDN。

## 修订规则

- 首次出现：provider revision 为 1；如果曾被删除，则从 tombstone revision 加 1。
- 内容改变：该 provider revision 加 1。
- 内容不变：不生成新 provider 文件。
- 任意新增、修改或删除：全局 index/manifest revision 加 1。
- 删除：manifest 记录 tombstone；必须显式传入 `--allow-delete`。

发布器以规范化后的 JSON 比较内容，会忽略管理员填写的 `revision_seq` 差异。

## 发布树

```text
aicc/driver-metadata/
  index.json
  index.json.cyobj
  v1/
    manifest-<revision>.json
    manifest-<revision>.json.cyobj
    providers/
      <provider>-<revision>.json
      <provider>-<revision>.json.cyobj
```

AICC 固定从 `https://<host>/aicc/driver-metadata/index.json` 开始，沿 index 中的 manifest ObjId 和 manifest 中的 provider ObjId 读取。发布器先调用 `NdnDirServer::scan_and_objectify`，再从对应 `.cyobj` 读取实际 FileObject ID 写入 manifest/index；它不会另算一套 ID。cyfs-gateway 关闭扫描后直接服务这些对象和 sidecar。普通静态 Web 服务器不能提供可验证的 PathObject，因此不能替换 `cyfs-dir`。

发布器会用 JSON 允许的尾随空白将小文件补齐到 12 KiB。这是 NDN LocalLink 生成 QCID 的最小尺寸要求，不改变 JSON 内容含义；不要在 `public/` 中手工去除这些空白。

## 发布命令的结果

`publish` 输出 JSON，其中 `outcome` 为：

- `published`：已经切换到新版本；
- `unchanged`：输入与线上一致；
- `dry_run`：只给出计划，没有写发布数据。

`added`、`changed`、`removed` 是本次差异。自动定时发布遇到删除会失败并保留当前线上版本，这是预期保护。

从 schema v1 升级到 v2 时，发布器会把已有 provider 视为内容变更，保留原有全局历史并为 provider 分配更高 revision；不需要清空发布目录。
