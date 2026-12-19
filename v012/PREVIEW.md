### Test release · 跨平台测试版

**Use a new, empty wallet for testing.** This preview connects to mainnet. Sending mail or broadcasting a payment spends real ZMR. Please verify the SHA-256 checksums before opening any file. [Browse the v0.1.2 source](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.2/v012).

ZecMail v0.1.2 adds the on-chain community, 512-byte portrait studio, Z Identity and experimental V2 orders. Windows, macOS and Linux use the same wallet core. Automatic transfer is interpreted by updated clients. Mainnet trading starts off. Existing orders require separate approval. Reading old history can take time.

| System | File |
| --- | --- |
| Windows x64 | Portable EXE, WebView2 required, unsigned |
| macOS Apple silicon | macos-arm64 DMG or app ZIP |
| macOS Intel | macos-intel DMG or app ZIP |
| Linux x86-64 | DEB for Ubuntu 24.04 or compatible systems |
| Android ARM64 | TEST APK with a separate app ID and temporary test signature |
| Browser wallet | Web.html includes the Orchard wallet, encrypted backup, signing and ZMAIL1 mail. Download the single HTML file and open locally in a current Edge or Chromium browser. |
| Offline reader | Viewer.html imports public snapshots for posts and market charts. Create and export pixel art without a wallet. |

The web wallet runs WebAssembly locally and uses a CORS-enabled node for network access. Export your encrypted backup before clearing browser data, moving the file or switching browsers. Both HTML files start with an empty public reader. Posting, minting and trading require a native build. [Browser instructions](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.2/v012/web-wallet/README.md).

**Preview only.** Use disposable test wallets. These packages have no independent security audit or physical-device compatibility certification. macOS uses ad hoc signing without Apple notarization. The Android test certificate is not an upgrade key. Back up the wallet and community identity before changing versions. Keep v0.1.1 if you still need the previous release. Do not bypass platform security warnings. Check the included SHA256SUMS.txt before use.

Only the portrait and mint ID transfer. Reputation, account levels and mail remain with the original user. Settlement reveals the parties' community identities, amount and receiving address. Reorganizations or inconsistent node data can cause loss. No escrow or refund protection. Never pay a listing with a regular transfer.

### 简体中文

本次测试版加入链上社区、512 字节头像画室、Z 身份及自愿启用的 V2 交易。旧挂单需要另行授权。首次打开可能需要回填社区历史。仅头像和编号可转让，信用与等级留在原账号。交割由新版客户端核验，链重组和节点异常仍可能造成损失。请勿直接转账购买。

**请用新建的空钱包测试。主网发送邮件和转账会花费真实 ZMR。** 本版未经独立安全审计。Windows 为未签名便携版，Mac 使用临时签名且未经 Apple 公证，Linux 提供 Ubuntu 24.04 兼容的 DEB。Android 使用独立测试签名，后续版本可能无法直接覆盖安装。使用前请备份并核对 SHA-256。

下载 Web.html 后用新版 Edge 或 Chromium 本地打开，无需安装桌面客户端。文件内置 WebAssembly，支持 Orchard 钱包、加密备份、本地签名及 ZMAIL1 邮件。节点需要允许跨域访问。移动文件、换浏览器或清理数据之前请先导出备份。仅阅读或画头像可以选 Viewer.html。两个网页版都需要导入公开快照才能查看社区和市场。发帖、铸造及交易请用原生客户端。

网页版已用临时钱包验证主网只读同步。证明、签名与邮件收发使用离线模拟资金测试，未广播真实交易。
