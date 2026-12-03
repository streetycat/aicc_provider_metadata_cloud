# 架构、身份与恢复

发布链路是：AICC metadata 源目录 → `feed.lock.json` → 内容寻址 item → Ed25519 `snapshot.jwt` → HTTPS 源站 → AICC `config_feed` 客户端。

`inbox/` 是事实源；`public/aicc/items/` 是不可变对象仓；`public/aicc/<channel>/snapshot.jwt` 是唯一原子切换点；`state/` 仅保存进程锁；NamedStore 和 `.cyobj` 只服务 cyfs-gateway local-link 传输，不参与 config_feed 信任判断。

发布身份由配置中的 `publisher` DID 和 `signing_kid` 指定。客户端不在线解析 DID，而是在 `system/publisher_trust` 中按完整 kid 找到 Ed25519 JWK，并按 namespace `aicc` 的 trust 值决定是否接收。轮换密钥时先把新 JWK 加入信任表，再用新 kid 发布；客户端接受后才能撤销旧 key。

发布顺序为：校验锁文件、写入缺少的不可变 item、生成未签名快照、签名并原子替换 `snapshot.jwt`、生成 cyfs-dir sidecar。中断发生在快照替换前不会暴露半次发布。

备份 `/etc/provider-metadata-cloud` 和 `/var/lib/provider-metadata-cloud`。恢复时保持 publisher DID、私钥、kid、源目录和 `feed.lock.json` 一致；先运行 `validate`，再运行 `publish`。不要删除仍可能被缓存快照引用的 item；至少保留 7 天。

客户端订阅配置使用源根 URL，例如 `https://aimeta.example.com`。诊断时分别检查 `/aicc/stable/snapshot.jwt` 和快照列出的 `/aicc/items/*.json`。
