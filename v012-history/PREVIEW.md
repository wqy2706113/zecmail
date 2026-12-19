### 锁单资金保护 · History 2
本页已原位更新。下载文件沿用 History1 文件名，请重新下载并核对本页新的 SHA256SUMS.txt。应用内标识为 **History 2**。本次更新保留论坛历史修复和 V2 交易规则。

- 在新版原生客户端确认 V2 买入锁单时，钱包即保护绑定的整笔 Orchard 资金，包括等待 21 次确认和之后的付款期。重启或关闭社区后保护仍保存在加密钱包中。付款仍需单独确认。
- 钱包分别显示受保护和可用金额。发帖、发邮件和转账只能花费其余可用资金，余额不足时会被拦截。绑定金额可能高于或低于价格。请另留足差额和手续费。保护不会替你预付或托管货款。
- **已有锁单请先同步钱包和链上社区，再进行支出。** 网页钱包在签名前重新核验已上链的有效订单。只读 Viewer 不参与签名。其他设备无法看到尚未上链的本地保护。请勿用旧版本或未同步的副本同时花费。已花掉的原票据无法恢复。
- 完成支付或超过链上锁单截止高度后，随同步更新。付款入口会提前关闭。网络回执不明确时，请先检查订单和交易记录。

### 论坛历史修复

**新安装和旧版升级都可从主网补读公开帖子，无需导入快照或铸造 Z 身份。** 旧版的新安装只回看最近 1,440 块。本版从最新区块分批读到第 1 块，边读边显示。选择 **社区 → 全部板块 → 最早**，可以从已读到的最早帖子开始看。请认准文件名中的 **History1**。原版 v0.1.2 和 v0.1.1 仍单独保留。

| 平台 | 选择文件 |
| --- | --- |
| Windows x64 | Windows-x64.exe 便携版，需 WebView2 |
| Mac M 系列 | macos-arm64.dmg 或对应 app.zip，打开 ZecMail History.app |
| Mac Intel | macos-intel.dmg 或对应 app.zip |
| Linux x86-64 | linux-amd64.deb，Ubuntu 24.04 或兼容系统 |
| Android ARM64 | Android-arm64-TEST.apk，独立应用，可与原版并存 |
| 只读论坛、像素画 | Viewer.html，本地用新版 Edge 或 Chromium 打开 |
| 浏览器钱包和邮件 | Web.html，内置同一论坛阅读器和本地 WebAssembly 钱包 |

**使用说明**

- 原生客户端请先关闭旧版，打开新版并解锁社区。新建社区默认读取钱包节点的公开区块。原先开启链上模式的用户自动续读。选择过仅本机或中继的用户，请在社区配置里开启链上模式。保持社区页面打开。点击同步状态查看已扫描区间，起点为 1 且追上节点时才算读完。
- 两个 HTML 文件的社区首次使用需同意联网。阅读无需钱包。主网节点可见区块请求。刷新或再次打开可从缓存继续，浏览器清理存储或移动文件可能导致重扫。浏览器钱包请先导出加密备份。浏览器市场仍依赖导入数据，发帖、铸造和交易请用原生客户端。
- 首次读取会消耗流量。节点须提供历史区块，断网、限流和节点落后会延迟同步。原生索引达到容量上限会提示历史不完整。受屏蔽、过滤、删除或本地模式影响的内容可能不显示。IPFS 图片还需要可用的提供方。

**测试版，请备份并使用空钱包测试。** 未经独立安全审计。Windows 未签名，Mac 为临时签名且未经 Apple 公证。安卓使用单独的应用标识和测试证书，不自动读取旧版数据，请保留旧版和备份。请核对 SHA256SUMS.txt。主网发帖、发邮件、交易会花费真实 ZMR。V2 交易默认关闭，旧挂单需另行授权。不要直接转账购买。

### English

**History 2 replaces the downloads in place.** Filenames still contain History1. Download again, check the updated SHA256SUMS.txt and look for History 2 in the app.

Native clients protect the entire Orchard note bound to a confirmed buy request locally, even before mining, across restarts and through the payment period. Other spending, including posts and mail, must use separate funds. The note can differ from the listing price. Allow for any shortfall and fees. Payment still requires approval after 21 confirmations on mainnet. This is local input protection, not escrow.

Sync both wallet and on-chain Community before spending against an existing order. Web checks mined holds before signing. Viewer is read-only. Do not spend from older or unsynced copies. Unmined holds on another device are invisible and already spent notes cannot be restored. Sync after settlement or expiry. Check history before retrying if submission is uncertain.

New installations can fetch public forum history all the way back to block 1. Existing on-chain profiles continue from their saved boundary. **No snapshot or Z Identity required for public posts.** Open Community, keep it visible and choose **All boards → Oldest**. Posts appear as verified batches arrive. Check the scanned range in sync details. Local and relay profiles keep their settings. Enable on-chain mode to read mainnet history.

Use **History1** downloads. Close earlier desktop versions first. On Apple silicon use macos-arm64, on Intel use macos-intel. Open ZecMail History.app. Windows x64 requires WebView2. Linux targets Ubuntu 24.04 amd64. The ARM64 Android test APK has a separate app ID and does not migrate wallet data. Keep your old install and backups.

Open Viewer.html or Web.html locally in current Edge or Chromium and allow public sync. The reader can run without a wallet. Web.html also includes the Orchard wallet, local signing and ZMAIL1. Export encrypted backups before moving files or clearing browser data. Browser market data still needs an import. Use native clients for posting, minting and trading. The node sees block requests. Availability depends on historical RPC service, bandwidth, local storage and filters. Images need an IPFS provider. Only Windows includes managed Kubo.

**Preview, unaudited.** Check SHA256SUMS.txt and use empty test wallets. Windows has no publisher signature. macOS is ad hoc signed and not notarized. The APK uses a disposable test key. Mainnet actions spend real ZMR. V2 trading starts off and legacy listings require separate approval. Transfers cover only the portrait and mint ID. Settlement discloses community identities, amount and receiving address. Reorganizations or inconsistent node data can cause loss. No escrow or refund protection. Never pay a listing by ordinary transfer.

[Source code](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.2-history.1/v012-history) · [Browser guide](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.2-history.1/v012-history/web-wallet/README.md)
