# Standalone operator tools

本目录中的脚本是可单独复制、审核和运行的运营工具，不会编译进 `provider-metadata-cloud`，也不要求目标机器安装或激活 BuckyOS。

- `create-standalone-cloud-bundle.sh`：在运营方控制的 Ubuntu 机器上生成独立 `did:web` 身份、publisher/gateway 配置、systemd unit，以及本地 CA 证书或 ACME 配置。
- `install-standalone-cloud-bundle.sh`：把 bundle 安装到标准目录；不安装二进制，不 enable/start 服务。
- `test-standalone-tools.sh`：在临时目录分别生成 LAN CA 和 ACME bundle，验证密钥、公钥、证书 SAN 和关键配置；不会执行安装脚本。

生成 bundle 时建议传入 `--aicc-zone-host`。工具会拒绝把 standalone cloud 配置成该 Zone host 或其子域名，避免 Zone resolver 的权威命名空间阻止静态 `did:web` 解析。

完整操作见[独立 did:web Cloud 部署](../docs/standalone-did-web-deployment.md)。

生产密钥必须由实际运营管理员在其控制的设备上生成。不要提交生成的 bundle、私钥、CA 私钥或 TLS 私钥。
