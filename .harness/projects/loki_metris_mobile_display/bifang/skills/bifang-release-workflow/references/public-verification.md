# 服务端随包公开验证材料

更新服务从文件读取公开验证材料时，在实际构建服务的成员目录提交 `update-verification.json`，用 `publicKeys` 数组列出 `update-verification/` 下各普通文件的相对路径。例如 `{"publicKeys":["update-verification/issuer.pem"]}`。以当前服务打包指南指定的二进制项目目录为准。PEM 文件与声明都要提交到用于构建的 Git 提交中。缺省声明或空数组适用于无随包公开验证文件的服务。

每个 PEM 文件仅存一个可解析的 `PUBLIC KEY`、`RSA PUBLIC KEY` 或 `CERTIFICATE`。使用项目受信来源导出的公钥或公有证书。服务协议使用原始或 Base64 编码公钥时，可从同一个已确认的公开身份导出 SPKI PEM 并在运行时按协议转换。带私钥的 PEM、编码格式无法区分公钥和私钥的文件、符号链接和目录均不符合此声明。运行服务需要的清单签名私钥按项目实际配置由部署系统单独注入。

Harness 构建以声明为输入，将文件与二进制写入同一个 ZIP 并保留声明路径。制品验收核对归档副本内文件的字节数与 SHA-256，并为每项记录 SPKI DER 的 SHA-256 公钥指纹。`build` 预览不列出这些文件，`--apply` 后到返回的 `manifest` 的 `verification.artifacts` 中查看 `publicVerification`。声明了文件但清单里没有该字段或缺少某个文件时，说明所用能力包版本还不支持随包公开验证材料，停止交付，先用 `packs sync` 或 `upgrade` 更新能力包再重新构建。部署时把同一份 ZIP 解包至同一版本目录，保留 `update-verification/`，按项目实际配置让服务读取部署后的文件。用运行实例读取结果或实际验签证据复核其指纹与制品清单、已分发信任锚和签名方公开身份的对应关系。
