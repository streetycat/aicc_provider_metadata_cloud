# 豆包 Agent Plan 发布示例

这三份文件取自 BuckyOS 提交 `0623a4b9f4a9f87f3dd552d3e951ea976e0abe31` 的 `src/frame/aicc/driver_metadata/`。

- [providers/doubao-agent-plan.provider.json](providers/doubao-agent-plan.provider.json) 定义 Agent Plan 的渠道规则。
- [models/doubao.model.json](models/doubao.model.json) 是豆包渠道共享的模型目录。
- [known-providers/doubao.known-provider.json](known-providers/doubao.known-provider.json) 是豆包共享的已知 Provider 目录，其中的 `doubao-agent-plan` 条目引用对应渠道规则。

`cargo test doubao_agent_plan_example` 使用临时目录和测试密钥发布这三项，并按 config_feed 客户端规则验证快照签名和对象 ID。

手动测试时，先用 [初始化命令](../../README.md#初始化) 建立独立测试目录。将这里的三个子目录复制到该目录的 `inbox/`，保留生成的 `feed.layout.json`。使用测试配置依次执行 `lock`、`validate`、`publish --dry-run` 和 `publish`。这是用于测试发布协议的三项快照，线上发布请使用完整源目录。
