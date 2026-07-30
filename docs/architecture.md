# 架构与数据安全

## 请求链路

```text
metadata JSON -> inbox -> publisher -> public + named-store
                                      |
AICC <- HTTPS/Nginx <- local NDN server
```

发布器和 NDN 服务是同一个二进制的不同子命令。`serve` 只监听 `127.0.0.1:3200`，公网只开放 Nginx 的 443。

## 三类身份和密钥

1. NDN 发布身份：Ed25519 私钥用于签发 `cyfs-path-obj`。对应公钥的 `kid` 必须存在于发布域名解析得到的 Zone Document，并获准 `zone:publish` scope。AICC 会从实际请求 host 解析 Zone Document，再校验 `kid`、权限、签名、host、path 和 ObjId。
2. HTTPS 身份：Nginx 使用可信 CA 签发的 TLS 证书。它只保护传输，不能替代 NDN 发布身份。
3. Linux 运行身份：服务以无登录的 `provider-metadata` 用户运行，私钥仅允许 `root` 和该组读取。

这三者不能互相替代。NDN 私钥不要提交到 Git、放进 inbox 或交给 metadata 编辑器。

metadata 下载端点按公开只读内容设计，安全目标是“可验证且不可伪造”，不是保密。JSON 中不得放 API token、账号口令或其他秘密；`provider_options` 可容纳自定义字段，发布前仍需人工检查。公网仅开放 80/443，3200 只监听回环地址。

## 持久目录

```text
/etc/provider-metadata-cloud/
  config.json                 程序配置
  store_layout.json           NDN store 布局
  zone-publish.pem            NDN 发布私钥

/var/lib/provider-metadata-cloud/
  inbox/                      管理员维护的完整输入集合
  public/                     发布树；index 最后原子切换
  named-store/                NDN 对象和 chunk 存储
  state/                      发布互斥锁
```

`public/v1/providers/<driver>-<revision>.json` 和 manifest 是不可变文件；`index.json` 是唯一的可变入口。发布过程中先写 provider，再写 manifest，最后原子替换 index。进程在 index 更新前中断只会留下未引用文件，不会形成半次发布。

## 备份与恢复

至少备份 `/etc/provider-metadata-cloud` 和 `/var/lib/provider-metadata-cloud`。恢复时保持域名、发布私钥和 `kid` 一致，然后启动服务。若仅丢失 `named-store/`，停止服务后保留 `public/`，重建空 store 并执行一次 `publish`；无内容变化时发布器不会重建 sidecar，因此推荐从备份恢复整个目录。不要手工修改 `public/` 或 `.cyobj` 文件。

Linux 上发布进程异常退出后，下一次发布会在对应 PID 已不存在时自动清理陈旧锁。若仍提示锁被占用，先用 `ps -fp "$(cat /var/lib/provider-metadata-cloud/state/publish.lock)"` 确认没有发布进程，再删除锁文件。
