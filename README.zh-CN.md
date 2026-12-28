<a name="top"></a>

<p align="center">
  <img src="docs/masquerade/v015/masquerade-zh.svg" width="100%" alt="Zecmail Masquerade v0.1.5 化妆舞会。你的身份，你的密钥，你的邮件。" />
</p>

<p align="center"><strong>Zecnero 加密邮件、公开社区与自托管钱包</strong></p>

<p align="center">
  <a href="#install"><img src="docs/masquerade/v015/get-zh.svg" width="31%" alt="下载 v0.1.5" /></a>
  <a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html"><img src="docs/masquerade/v015/viewer-zh.svg" width="31%" alt="下载免钱包的 HTML 阅读器" /></a>
  <a href="#verify"><img src="docs/masquerade/v015/verify-zh.svg" width="31%" alt="验证与源码" /></a>
</p>

<p align="center"><a href="#tour">社区与邮件</a> &nbsp; <a href="#studio">画室</a> &nbsp; <a href="#network">节点与费用</a> &nbsp; <a href="#backup">备份</a> &nbsp; <a href="README.md">English</a></p>

<a name="preview"></a>

## 画板与挖矿 · v0.1.5 预发布版

**[安卓 ARM64 APK](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Masquerade-0.1.5-Canvas-Android-arm64.apk)**　 [全平台下载](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-canvas-mining-preview.1)　 [验证文件](#verify)

在手机上画出卫星轨道，把公式和图一起发到社区。读者打开帖子时，客户端会根据链上内容直接绘制图形，无需 IPFS。

<p align="center">
  <a href="docs/masquerade/v015/android/community-zh.png"><img src="docs/masquerade/v015/android/community-zh.png" width="32%" alt="安卓版社区首页，包含五个公开板块与发帖编辑器。" /></a>
  <a href="docs/masquerade/v015/android/orbit-zh.png"><img src="docs/masquerade/v015/android/orbit-zh.png" width="32%" alt="一篇完整的社区帖子，同时展示 LaTeX 公式和卫星轨道图。" /></a>
  <a href="docs/masquerade/v015/android/mining-zh.png"><img src="docs/masquerade/v015/android/mining-zh.png" width="32%" alt="安卓 CPU 挖矿页，包含示例算力、矿池反馈和停止挖矿按钮。" /></a>
</p>

<p align="center"><sub>社区首页　·　公式与画板　·　CPU 挖矿</sub><br/><sub>点击可看大图。手机界面使用模拟账号和算力。</sub></p>

[查看画板编辑器](docs/masquerade/v015/android/canvas-zh.png)　 [试用离线画板](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Canvas-Demo.html)　 [体验挖矿动画](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Mining-Demo.html)

<details>
<summary><strong>在安卓手机上挖矿</strong>　启动、停止与耗电</summary>

预发布版 30017 支持 Android 7 及以上的 ARM64 手机。升级前先做完整加密备份。挖矿默认关闭。

1. 解锁已备份的主网钱包，打开「挖矿」，选择矿池或支持 SOLO 的端点，核对收款地址。
2. 建议先用节能档（1 线程）。均衡档最多使用 2 线程，全速档最多 4 线程。允许通知，再手动确认本次启动。
3. 切到后台、手机锁屏或低电量时仍可继续运行，会持续耗电。可在通知栏或应用内点「停止挖矿」。

电池温度达到 42 °C 或系统发出严重过热警告时，应用会停止挖矿。锁定钱包、移除应用任务或关闭通知也会停止。系统省电策略可能中断运行。每次重新启动都需要你确认。

[安卓构建记录](https://github.com/wqy2706113/zecmail/actions/runs/52287407777)　 [安卓客户端源码](https://github.com/wqy2706113/zecmail/tree/4635a9d5778e1ce17371cfe13f9d5fe513155fc5/v015)　 [矿工源码与许可证](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Android-Miner-Sources.tar.gz)

</details>

**想先逛逛？不用创建钱包。** 下载 [Viewer.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html)，[校验文件](#verify)后用浏览器打开。联网后可以浏览五个公开板块，也可以断网[画一张像素头像](#studio)。两种玩法都不需要助记词或 ZMR。

<sub>这是独立开发、未经审计的软件。主网交易会花费真实 ZMR。以下画面取自 v0.1.5 客户端，使用虚构账号和模拟网络数据。</sub>

<a name="tour"></a>

## 公开提问，私下回信

> 如果只能给十年后的自己寄一张照片，你会选哪张？

星轨在「自由频道」问了所有人。小月想起一张合照，答案只想讲给星轨听。

[![v0.1.5 社区里的五个板块、星轨的提问和右侧区块动态。](docs/masquerade/v015/forum-zh.png)](docs/masquerade/v015/forum-zh.png)

<details>
<summary><strong>拆开小月的信</strong>　她选了哪张照片？</summary>

两人已经交换过签名邮件名片，也核对了密钥指纹。小月打开「写邮件」，选择强制使用 HPKE，给这封信再加一层加密。

![小月写给星轨的信，讲起他们第一次去天文台的那个雨夜。](docs/masquerade/v015/mail-zh.png)

![发件人在本机签名，信件装入 Orchard 屏蔽交易的备注里，收件人在本机解密、验签。](docs/masquerade/v015/route-zh.svg)

**星轨当时没开电脑，也能收到吗？** 可以。普通 ZMAIL1 邮件装在 Orchard 屏蔽交易的备注里。启用 HPKE 后，正文还会用收件人的独立邮件公钥加密。交易进入区块后，星轨下次打开钱包，同步到这个区块就能收信。「已确认」说明交易已上链，无法判断对方是否已读。

邮件只能在兼容的钱包之间收发。像 `luna@zecmail` 这样的别名方便你在本机辨认联系人。发送前请核对完整地址和指纹，Gmail 等普通邮箱收不到这种信。

[了解邮件加密](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MAIL-PRIVACY.zh-CN.md)　 [附件与 Markdown](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/Markdown.md)

</details>

<details>
<summary><strong>旁人能看到什么？</strong>　公开发帖、图片分享与本地收藏</summary>

帖子、回复、点赞和关注都会留下带签名的公开记录。删除请求无法抹去已经上链的历史。收藏、屏蔽名单和过滤词保存在本机。

每篇帖子最多引用 9 张公开的 IPFS 图片，链上记录图片的内容标识。新读者要看到原图，至少需要一台持有该图片的设备在线并能与读者连通。桌面版按默认设置运行、社区保持解锁时，可以分享图片。其他读者也能选择「帮忙保存 → 保存并共享」，这样即使原作者关机，图片仍有机会被读到。

通过公共网关读图时，网关能看到图片标识和你的网络地址。Android 默认可以看图，共享图片则需要本地另行运行 Kubo 服务。

[图片分享指南](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/IPFS.md)　 [社区规则](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/COMMUNITY_RULES.md)

</details>

<a name="studio"></a>

## 512 字节，画一张自己的头像

试试给火箭换个颜色，或者在湖边点一盏灯。画布有 32 × 32 个像素，每个像素可以选 16 种颜色。一个字节放得下两个像素，**整幅画刚好 512 字节**。

![三幅可以下载改画的像素作品，依次为火箭、湖上日落和太空狐狸。](docs/masquerade/v015/identity.svg)

<p align="center"><strong>选一幅原图下载，每幅 512 字节</strong><br/>
<a href="https://raw.githubusercontent.com/wqy2706113/zecmail/main/docs/masquerade/v015/rocket.bin">小火箭</a> &nbsp; &nbsp; <a href="https://raw.githubusercontent.com/wqy2706113/zecmail/main/docs/masquerade/v015/sunset.bin">湖上日落</a> &nbsp; &nbsp; <a href="https://raw.githubusercontent.com/wqy2706113/zecmail/main/docs/masquerade/v015/fox.bin">太空狐狸</a></p>

打开 [Viewer.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html)，选「像素画室 → 导入 BIN / HEX」，载入刚才下载的 `.bin`。用鼠标画，也可以按方向键移动、空格键上色。关掉页面前记得保存 PNG 或导出 512 字节原图。整个过程可以离线完成，作品不会自动发布。

<details>
<summary><strong>看看画室和 Z 身份市场</strong>　卖掉头像，等级会跟着走吗？</summary>

![客户端像素画室的 16 色调色板、带光环的行星和头像预览。](docs/masquerade/v015/studio-zh.png)

在桌面或 Android 客户端里，你可以选择把头像原图直接铸造到链上，不依赖 IPFS。铸造编号唯一，图案可以复制。不铸造也能发帖和写信。

**交易只转让头像和铸造编号。** 社区账号、信用、等级和密钥仍归原持有人。新版原子交易锁单后，需等 6 次确认才能付款，旧订单可能需要 21 次。请以应用给出的付款期限为准，切勿直接转账到挂单地址。

[交易规则](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MASQUERADE.md#mainnet-z-identity-listings)　 [图解等级与交易](docs/masquerade/tour.zh-CN.md#z-身份市场)

</details>

<a name="install"></a>

## 下载 v0.1.5 标准版

要使用画板或 CPU 挖矿，请选择**[预发布版](#preview)**。下表为标准版。

v0.1.5 在桌面版里加入了 Zecnero 全节点。第一次使用时可以让自己的电脑核对区块，打开社区后还能通过 IPFS 分享公开图片。Android 和浏览器默认连接公共节点。

**[标准版更新说明与下载](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-masquerade)**　 [验证下载](#verify)　 [从旧版迁移](#backup)

| 设备 | 下载 | 使用前请留意 |
| --- | --- | --- |
| Windows x64 | [便携版 EXE](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Windows-x64.exe) | 需要 WebView2，内置节点需要 WSL 2。 |
| Mac | [Apple 芯片 DMG](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-macos-arm64.dmg) 或 [Intel DMG](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-macos-intel.dmg) | 在「关于本机」里查看芯片型号。Mac 内置节点处于实验阶段。 |
| Linux x64 | [Debian 安装包](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-linux-amd64.deb) | 在 Ubuntu 24.04 上构建，使用 WebKitGTK 4.1。 |
| Android ARM64 | [签名 APK](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Android-arm64.apk) | Android 7 及以上，沿用 v0.1.4 的签名证书。 |
| 浏览器阅读器 | [Viewer.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html) | 联网看帖、离线画画，无需钱包。 |
| 浏览器钱包 | [Web.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Web.html) | 管理钱包、本机签名、收发普通邮件、阅读社区。 |

发帖、HPKE 邮件、身份交易、付费置顶和完整备份请用桌面或 Android 客户端。两个 HTML 版本都可以下载，校验后用兼容的浏览器在本机打开。

<a name="network"></a>

<details>
<summary><strong>首次启动连哪个节点？</strong>　本地节点、历史回填和公共节点请求量</summary>

全新安装的桌面版默认使用随附的 Zecnero 1.0.1 全节点。首次启动请至少留出 **20 GiB 可用空间**，之后还要给区块数据预留增长空间。Windows 用户需自行准备默认的 x86-64 WSL 2 发行版，并设置普通用户。

Android 和浏览器版默认使用公共节点。阅读器要点同步才会开始请求，它的节点设置和浏览器钱包相互独立。桌面和 Android 客户端升级时会保留已保存的设置。

如果你已经有自己的节点，在「节点设置」里选好并保存测试，就不用再下载一份区块链。本地模式连接失败时会保持离线。客户端先读取近期区块，钱包和社区都解锁时，会在后台继续回填较早的帖子。

[节点设置](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/NODES-AND-IMAGES.md)　 [桌面与 Android 请求量](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/COMMUNITY-RPC.md)　 [浏览器请求量](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/release-web/RPC-BUDGET.md)

</details>

<details>
<summary><strong>哪些操作花 ZMR？</strong>　邮件、发帖和付费置顶的费用去向</summary>

看帖和画画免费。签名前请核对预览中的收款地址、网络手续费和总额。网络手续费没有固定收款地址。

| 操作 | 除网络手续费外的支出 |
| --- | --- |
| 发邮件 | 每个备注分片向收件人支付 0.00000054 ZMR，项目服务费为零。 |
| 发帖或回复 | 无额外费用。展开预览可以核对金额为零的备注地址。 |
| 置顶 6 小时 | 单板块基础服务费 0.2 ZMR，全社区 2 ZMR。预览列出由开发者控制的金库地址、折扣后的实付服务费，以及替换席位时需另付的补偿。 |

锁定席位和付款需要分两次确认。即使最终没有获得席位，锁单也可能产生网络手续费。[查看费用明细与完整金库地址](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/PAYMENTS.md)

</details>

<a name="backup"></a>

<details>
<summary><strong>准备换设备？</strong>　把社区身份和邮件密钥一起带走</summary>

**仅靠钱包助记词无法找回独立的社区身份和邮件密钥。** 两种备份都使用 `.zmb` 后缀，迁移时要认准「完整备份」。

1. 解锁钱包和社区，在「密钥与备份」里选择「完整备份」。把文件保存到应用目录之外，妥善保管原钱包、社区和独立邮件密码。
2. 在新设备选择相同网络，使用空白配置，先点「恢复完整备份」，不要提前创建钱包。
3. 核对完整的社区公钥。同步后检查邮件、等级和头像，确认无误前保留原设备数据。IPFS 文件需另外备份。

[备份格式与设备迁移](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MASQUERADE.md#backup-and-device-migration)

</details>

<a name="verify"></a>

## 验证下载与查看源码

**画板与挖矿预发布版**　[校验清单](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/SHA256SUMS.txt) · [清单签名](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/SHA256SUMS.txt.sig) · [发布公钥](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-release-public.pem) · [各平台源码说明](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-canvas-mining-preview.1)

**标准版**　[8 项构建任务全部通过](https://github.com/wqy2706113/zecmail/actions/runs/51506975603)，对应提交 [d593311](https://github.com/wqy2706113/zecmail/commit/d5933115adafdad22d57e2629256cd63021dc3b4)。请从[发行标签的 `v015/` 目录](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015)查看本版源码。默认分支中仍有旧版代码。

<details>
<summary><strong>如何核对下载文件？</strong>　签名、校验值和 Android 证书</summary>

请使用**同一版本**的校验文件。预发布版使用上方链接。标准版请下载[发布公钥](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-release-public.pem)、[校验清单](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/SHA256SUMS.txt)和[清单签名](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/SHA256SUMS.txt.sig)。在文件所在目录执行第一行，算出下载公钥的[指纹](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/release-signing/FINGERPRINTS.txt)。先与独立可信渠道提供的指纹核对，一致后再执行第二行验证清单签名。

```sh
openssl pkey -pubin -in Zecmail-release-public.pem -outform DER | openssl dgst -sha256
openssl dgst -sha256 -verify Zecmail-release-public.pem -signature SHA256SUMS.txt.sig SHA256SUMS.txt
```

看到 `Verified OK` 后，再将文件名和 SHA-256 与清单逐项比较。任一项不符，请停止安装。Android APK 还使用[长期签名证书](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Android-cert.pem)。Windows 版未做 Authenticode 签名，macOS 版使用临时签名，未经 Apple 公证。

[各平台验证步骤](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/release-signing/VERIFY.md)

</details>

<details>
<summary><strong>如何从源码构建标准版？</strong>　Rust、Tauri 与浏览器 WASM</summary>

```sh
git clone --depth 1 --branch zecmail-v0.1.5-masquerade https://github.com/wqy2706113/zecmail.git zecmail-015
cd zecmail-015/v015
```

先看[发布工作流](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/.github/workflows/release-masquerade-015.yml)和[内置节点构建记录](https://github.com/wqy2706113/zecmail/actions/runs/51505677875)。构建时会从锁定依赖的 Rust 源码编译浏览器钱包，并对比 HTML 文件内的 WASM 和工作线程代码。离线交易测试使用模拟数据。

[WASM 构建说明](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/wasm-core/BUILD.md)　 [桌面客户端](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui)　 [Android 构建](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/release-android)　 [发行源码 ZIP](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-src.zip)

</details>

## 参与项目

[图解手册](docs/masquerade/tour.zh-CN.md)　 [报告问题或提出建议](https://github.com/wqy2706113/zecmail/issues)　 [上游贡献指南](CONTRIBUTING.md)　 [安全问题反馈](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/zecmail/SECURITY.md)

反馈时请注明软件版本、操作系统和复现步骤。千万别在公开讨论区上传助记词、私钥、备份文件或私人邮件。

特别感谢 **PyromaniHack**、**tamby_** 和 **CypherNayt** 对早期版本的反复测试，也感谢每位提交反馈、翻译和代码的朋友。

<table align="center">
  <tr>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-pyromanihack.webp" alt="PyromaniHack avatar" width="56" /><br /><sub><strong>PyromaniHack</strong></sub></td>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-tamby.webp" alt="tamby_ avatar" width="56" /><br /><sub><strong>tamby_</strong></sub></td>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-cyphernayt.webp" alt="CypherNayt avatar" width="56" /><br /><sub><strong>CypherNayt</strong></sub></td>
  </tr>
</table>

感谢 Zecnero [节点](https://gitlab.com/zecnero/zecnerod)、[钱包](https://gitlab.com/zecnero/zecnero-wallet)和[桌面界面](https://gitlab.com/zecnero/zecnero-wallet-gui)的贡献者。[上游 README](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/UPSTREAM-README.md)　 [MIT](LICENSE-MIT) 或 [Apache 2.0](LICENSE-APACHE) 双许可，第三方组件保留各自许可。

<p align="center"><a href="#top">返回顶部 ↑</a></p>
