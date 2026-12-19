### Community, Z Identity and opt-in market settlement

ZecMail v0.1.2 adds the on-chain community, 512-byte portrait studio, Z Identity and experimental V2 orders. Windows, macOS and Linux use the same wallet core. Automatic transfer is interpreted by updated clients. Mainnet trading starts off. Existing orders require separate approval. Reading old history can take time.

| System | File |
| --- | --- |
| Windows x64 | Portable EXE, WebView2 required, unsigned |
| macOS Apple silicon | macos-arm64 DMG or app ZIP |
| macOS Intel | macos-intel DMG or app ZIP |
| Linux x86-64 | DEB for Ubuntu 24.04 or compatible systems |
| Android ARM64 | TEST APK with a separate app ID and temporary test signature |
| Browser | Viewer.html opens locally. Import a public snapshot to read posts or view the market. Create and export pixel art without a wallet. |

The viewer cannot access your wallet, send mail or sign transactions. Never enter a recovery phrase into the viewer. The full web wallet is a separate build.

**Preview only.** Use disposable test wallets. These packages have no independent security audit or physical-device compatibility certification. macOS uses ad hoc signing without Apple notarization. The Android test certificate is not an upgrade key. Back up the wallet and community identity before changing versions. Keep v0.1.1 if you still need the previous release. Do not bypass platform security warnings. Check the included SHA256SUMS.txt before use.

Only the portrait and mint ID transfer. Reputation, account levels and mail remain with the original user. Settlement reveals the parties' community identities, amount and receiving address. Reorganizations or inconsistent node data can cause loss. No escrow or refund protection. Never pay a listing with a regular transfer.

### 简体中文

本次测试版加入链上社区、512 字节头像画室、Z 身份及自愿启用的 V2 交易。旧挂单需要另行授权。首次打开可能需要回填社区历史。仅头像和编号可转让，信用与等级留在原账号。交割由新版客户端核验，链重组和节点异常仍可能造成损失。请勿直接转账购买。

建议用新建的测试钱包体验。Windows 为便携版，Mac 为临时签名且未经 Apple 公证，Android 为独立测试签名，不能直接覆盖旧版。Viewer.html 是支持导入公开快照的阅读与头像创作工具。此文件没有钱包、邮件或签名功能。安装前请备份，核对校验值。
