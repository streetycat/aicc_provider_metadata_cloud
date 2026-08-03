# NDN 发布身份生成与登记

发布身份用于签发 PathObject，与 HTTPS 证书是两套独立密钥。本工程要求 Ed25519 PKCS#8 PEM 私钥；AICC 根据 PathObject 的 `kid`，从请求 host 对应的权威 Zone Document 中取得公钥并检查 `zone:publish` 权限。

如果 metadata cloud 自己控制独立 hostname，优先使用[独立 did:web Cloud 部署](standalone-did-web-deployment.md)：由运营管理员在 cloud 侧生成自己的密钥并静态发布 `/.well-known/did.json`，无需修改 AICC 所在 BuckyOS Zone。下文“登记到现有 Zone Document”只适用于确实要复用已有 Zone hostname 的部署。

## 1. 在安全的管理机器生成密钥

不要在 Git 工作区、共享目录或 metadata 服务器的 inbox 中生成生产私钥。在 Ubuntu 管理机器执行：

```bash
install -d -m 0700 ~/provider-metadata-identity
cd ~/provider-metadata-identity
umask 077
openssl genpkey -algorithm ED25519 -out zone-publish.pem
openssl pkey -in zone-publish.pem -check -noout
```

为便于轮换，建议 key id 包含用途和年份：

```bash
PUBLISH_KID='#provider-metadata-publish-2026'
```

从 PEM 私钥导出 Ed25519 公钥的 JWK `x`。Ed25519 DER 公钥最后 32 字节是原始公钥：

```bash
PUBLIC_X="$(
  openssl pkey -in zone-publish.pem -pubout -outform DER \
    | tail -c 32 \
    | base64 -w 0 \
    | tr '+/' '-_' \
    | tr -d '='
)"
printf '{"kty":"OKP","crv":"Ed25519","x":"%s"}\n' "$PUBLIC_X"
```

保存输出的 JWK 和 `PUBLISH_KID`。JWK 是公钥，可以交给 Zone 管理员；`zone-publish.pem` 是私钥，不能发送到聊天、工单或 Git。

## 2. 登记到权威 Zone Document

Zone 管理员需要在现有 Zone Document 的 `verificationMethod` 中追加一个条目，并在 `keyScope.zone:publish` 中引用完全相同的 key id。不要覆盖已有 key 或 scope。

下面只是需要合并的字段示例，`<ZONE_OWNER_DID>` 和 `<PUBLIC_X>` 必须替换。`controller` 应与现有 Zone Document 默认验证密钥的 Owner controller 一致：

```json
{
  "verificationMethod": [
    {
      "id": "#provider-metadata-publish-2026",
      "type": "Ed25519VerificationKey2020",
      "controller": "<ZONE_OWNER_DID>",
      "publicKeyJwk": {
        "kty": "OKP",
        "crv": "Ed25519",
        "x": "<PUBLIC_X>"
      }
    }
  ],
  "keyScope": {
    "zone:publish": [
      "#provider-metadata-publish-2026"
    ]
  }
}
```

更新后的 Zone Document 必须：

1. 保留原有 DID、设备、服务、验证密钥和 scope；
2. 提高 `version_seq`，更新 `iat/exp`；
3. 由 Zone 的权威 Owner/维护密钥签名；
4. 通过该 Zone 实际使用的 BNS/DID 权威发布流程发布；
5. 等待 AICC 所在 Zone 重新解析后能看到新增 key 和 `zone:publish`。

当前 beta 2.2 没有一个可在本工程中直接调用的通用“修改远端 Zone Document”命令；不同 Zone 的权威发布后端可能不同。因此本工程只生成和使用发布密钥，不会擅自修改 BuckyOS 本地缓存或远端 BNS。没有完成权威登记时，curl 可能下载成功，但 AICC 会因 unknown kid 或 scope 不足拒绝 metadata。

局域网测试有一个更短的路径：新建 Zone 的 `keyScope` 默认为空，此时 beta 2.2 会把 Zone 的标准能力键 `#main_key` 作为 `zone:publish` 的兼容回退。完全自控且可随时重建的测试 Zone 可以暂时使用 Owner 主私钥，并将发布器的 `signing_kid` 设为 `#main_key`，无需先修改 Zone Document。只要 `keyScope` 已经包含任何条目，这个回退就会关闭；此时必须显式配置 `zone:publish`。

不要在正式环境复制 Owner 主私钥到发布服务器。正式环境仍应使用本节生成的独立发布密钥，并通过 Zone 的权威维护流程登记。

## 3. 安装私钥并保持 kid 一致

把私钥通过安全介质传到 metadata 服务器：

```bash
sudo install -o root -g provider-metadata -m 0640 \
  /安全位置/zone-publish.pem \
  /etc/provider-metadata-cloud/zone-publish.pem
```

初始化发布器时使用同一个 key id：

```bash
sudo -u provider-metadata provider-metadata-cloud \
  --config /etc/provider-metadata-cloud/config.json init \
  --host metadata.example-zone.com \
  --data-dir /var/lib/provider-metadata-cloud \
  --signing-key-path /etc/provider-metadata-cloud/zone-publish.pem \
  --signing-kid '#provider-metadata-publish-2026'
```

以下三处必须逐字一致：

- 发布器配置的 `signing_kid`；
- PathObject JWT header 中的 `kid`；
- Zone Document `verificationMethod[].id` 和 `keyScope.zone:publish[]`。

## 4. 轮换和撤销

轮换时先生成新 key、发布包含新旧两个 key 的 Zone Document，再切换发布器并完成一次发布。确认所有客户端已接受新 key 后，才从 `keyScope.zone:publish` 和 `verificationMethod` 删除旧 key。私钥疑似泄露时应立即停止发布服务、撤销旧 key，并以更高 `revision_seq` 使用新 key 重新发布。
