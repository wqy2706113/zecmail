[返回首页](../../README.zh-CN.md)　 [下载与安装](../../README.zh-CN.md#install)　 [English](tour.md)

# Zecmail Masquerade 图解手册

跟着一盒旧磁带，试着从公开讨论转到一封私信。这里保留了 v0.1.3 的示例画面和故事。文中的下载、协议和源码链接指向 v0.1.5。当前界面请看[新版演示](../../README.zh-CN.md#tour)。

## 凌晨 2:17 的那盒磁带

你从抽屉里翻出一盒旧磁带。标签上的节目名被人划掉了，旁边用铅笔写着「凌晨 2:17」。按下播放键，先是一阵雨声，接着响起三个钢琴音，然后是一列火车驶出站台的声音。

你在「幽灵档案」发帖，问有没有人听过这段录音。Luna 说她也有一份。她在主页留了 Zecmail 名片，你们通过彼此信任的渠道核对指纹后，她给你寄来一封私信。等弄清了电台节目的名字，你又回到帖子里，告诉那些一起找线索的人。

<img src="cn-devices.webp" width="100%" alt="同一条旧磁带线索在 Zecmail 电脑端和手机端的社区界面中展示。" />

<sub>电脑与手机画面均由 v0.1.3 前端离线渲染。以下人物、邮件、余额和市场成交记录均为演示数据。</sub>

## 认识 Zecmail

Zecmail 是基于 Zecnero 的独立开源应用。钱包通过屏蔽交易传递私人信件，社区则用独立密钥为公开发言签名。你可以一直把这两种身份分开，也可以主动公布邮件名片或打赏地址，让读者找到你。

**从这里开始**　 先用[只读社区](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html)随意逛逛，无需创建钱包。想写信、发帖、铸造头像或交易，可以[下载原生客户端](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-masquerade)。想知道设备上运行了什么，可以[查看本版源码](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015)。

### 设计原则

| 你的选择 | 在 Zecmail 里意味着什么 |
| --- | --- |
| 自己保管密钥 | 你可以把身份带到新设备，也需要亲自保存好恢复所需的备份和密码。 |
| 决定谁能看到 | 邮件发送给兼容的收件人。社区帖子则向所有人开放，连没有钱包的人也能阅读。 |
| 核实通信对象 | 签名可以证明哪把密钥签过这封信。要确认密钥属于谁，还得通过可信渠道核对完整指纹。 |
| 花费前先复核 | 每次授权交易前，先检查收款地址、金额和网络手续费。 |

### 化妆舞会带来了什么

过去打开 Zecmail，首先看到的是收件箱。现在，从同一个客户端还可以进入五个公共板块、像素画室、Z 身份市场和付费置顶。原生版增加了可选 HPKE 邮件、加密附件和社区身份完整迁移。v0.1.5 同时覆盖两种 Mac 芯片，并提供两款浏览器版本。

**原生客户端语言**　 简体中文　 English　 한국어

## 私密邮件

你离线时，Luna 也能把信寄出。等钱包同步到相关区块，客户端会重新组装邮件、解密正文并检查签名。在收件箱里，你能分别看到签名是否有效、联系人指纹是否核验过。

<img src="cn-mail.webp" width="100%" alt="Luna 发来的加密回信，收件箱分别显示了 Orchard 保护、HPKE 加密和身份核验状态。" />

1. **交换名片。** 取一个别名，通过文件或二维码分享公开名片。`luna@zecmail` 是本地身份标签，其他人也可能取同一个名字。邮件只能发送给兼容的钱包，无法投递到普通互联网邮箱。
2. **写信和复核。** 使用纯文本或 Markdown 编辑。发送前查看收件人、加密方式、Memo 分片数量及总支出。分片增多可能提高手续费。
3. **跟踪交易。** 发件箱在本地加密保存寄出的信件。「已确认」表示交易已被区块收录，无法据此判断对方是否读过信。

<details>
<summary><strong>收不到邮件、发送结果不明确或遇到骚扰时怎么办？</strong></summary>

先确认钱包同步进度。如果发件箱提示广播结果未知，请在交易记录里核对交易 ID。直接重发可能导致重复支出。

屏蔽发件人后，本机收件箱会过滤对方的邮件。对方仍能提交链上交易。解除屏蔽时，可以选择是否恢复屏蔽期间的邮件。

</details>

## 隐私钱包

总余额和此刻能花的钱可能不同。例如，一笔尚未结算的市场锁单可能暂时占用一部分资金。准备转账时，先看「可用余额」。

<img src="cn-wallet.webp" width="100%" alt="钱包概览展示总余额、锁单保护金额、Orchard 可用余额及最近的收款记录。" />

- 创建钱包或用助记词恢复。使用资金前核对网络并确认扫描进度。
- 生成收款地址，展示收款二维码，预览屏蔽转账。签名前和收款人核对完整地址。
- 查看交易 ID 和确认数。在设置中选择公共节点、自建节点或自定义 RPC 地址。
- 支持导入透明地址 WIF 私钥，也可以用查看密钥建立观察钱包。查看密钥可能暴露交易隐私，仅有入账查看权限时无法准确计算可花费余额。

## 链上社区

<img src="cn-community.webp" width="100%" alt="社区首页包括节点同步面板、五个板块、发帖编辑器、热门话题和最近区块。" />

| 板块 | 可以从这样一句话聊起 |
| --- | --- |
| 自由频道　 Frequency | 只能给十年后的自己留一张照片，你会选哪张？ |
| 深网探索　 Deep Web | 还有人在维护自己的纯文本主页吗？ |
| 幽灵档案　 Ghost Files | 有人能凭三个钢琴音认出一档电台节目吗？ |
| 密码朋克　 Cypherpunk | 公开分享一张照片前，你会先检查哪些细节？ |
| 午夜树洞　 Midnight | 城市终于安静下来了。今晚你在听哪首歌？ |

**寻找感兴趣的内容。** 搜索昵称、正文或 `#话题`，在最新动态、关注列表、24 小时热榜和本周热榜之间切换。打赏金额不参与热度排名。

**加入讨论。** 在链上模式中，回复、转发、关注和点赞都会发布签名事件，并产生网络手续费。收藏、关键词过滤、屏蔽和本地举报保存在本机。本地举报会在你的界面隐藏帖子，不会通知管理员。

**从上次离开的地方继续读。** 新帖和回复会进入未读统计，自己的操作、被屏蔽内容和后台补齐的历史帖子不计入新增未读。

<details>
<summary><strong>为什么有些老帖一开始看不全？</strong></summary>

客户端优先读取最近的区块。钱包和社区同时解锁后，原生客户端会在后台向第 1 块回填。切换到信箱时扫描仍可继续，锁定后暂停，重新解锁后可续读。较早的作者资料、回复和原帖可能稍后才出现。

打开同步详情可以查看已经建立索引的区块范围。节点落后、索引容量不足都可能影响进度。客户端会检查区块之间的链接、交易 Merkle 根和事件签名，仍需依赖所选节点判断主链。可选中继模式另有数据可见性与留存规则。

[区块读取机制](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/CHAIN.md)　 [社区规则](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/COMMUNITY_RULES.md)　 [中继说明](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/RELAY.md)　 [查看手机布局](cn-phone.webp)

</details>

## Z 身份

### 一张头像，512 字节

<img src="pixel-studio.png" width="100%" alt="客户端内置的幼苗、行星、狐狸、机器人和落日五幅像素作品。" />

从一张空白画布开始，也可以打开现成的模板。开启镜像后，画好左耳，右耳就会一起出现。拿取色器调整毛色，再用填充工具补上围巾。右侧的实时预览会告诉你，这只狐狸缩成头像以后还能不能看清。

<img src="cn-studio.webp" width="100%" alt="像素画室中的狐狸、32 乘 32 画布、16 色调色板及实时预览。" />

16 种颜色，每个像素只需 4 位。**32 × 32 × 4 位，刚好是 512 字节。** 这些字节保存了整张原图，签名和链上封装另占空间。头像可以直接上链，无需 IPFS 托管。铸造前会显示手续费。即使不铸造，也可以发帖和收发邮件。

<details>
<summary><strong>查看我的身份、公钥与跨设备核对入口</strong></summary>

<img src="cn-profile.webp" width="100%" alt="Luna 的身份页展示铸造编号、社区信用、头像和在线成长时长。" />

你可以从自己持有的头像里选择一个使用，也可以自行决定是否绑定邮件公钥。在「我的身份 → 社区账号与设备」里，可以对照两台设备的网络和完整社区公钥。即便恢复的是同一个钱包，分别新建的两个社区账号也可能拥有不同的密钥。

</details>

## 从电子到可观测宇宙

<img src="cn-levels.webp" width="100%" alt="全部 14 个成长等级，从零小时的电子到 3200 小时的可观测宇宙。" />

社区里有三套独立的记录，分别回答三个问题。

| 记录 | 如何计算 |
| --- | --- |
| 在线等级 | 持有 Z 头像、保持社区解锁和节点在线时，使用钱包、邮件或社区都可累计。每个 UTC 日最多计 8 小时。你可以选择将累计分钟数公开上链，发布会产生手续费。 |
| 社区信用 | 发帖加 2 分，回复或转发他人加 1 分，获得有效点赞加 3 分。三项每日上限依次为 10、10、30 分。自赞和重复点赞不计入。 |
| 置顶优惠 | 按达到 21 次确认的链上记录统计符合条件的活跃小时。同一 UTC 小时贡献多次也只计一次。仅靠在线时长无法获得优惠。 |

## Z 身份市场

创作者用 ZMR 挂单，买家按标价锁单，核对付款详情后自行决定是否签名。兼容客户端验证符合规则的付款后，才会显示新的持有人。

**成交时，头像与铸造编号一起转移。** 卖家仍保留自己的社区账号、信用分、成长等级、邮件密钥和钱包。

<img src="cn-market.webp" width="100%" alt="客户端内置的示例 K 线和成交列表，图中数字均为离线样本。" />

<sub>以上为客户端内置的离线示例行情，不含真实成交。原生客户端可以切换小时、日和周 K 线。</sub>

<details>
<summary><strong>从挂单到转让，中间发生了什么？</strong></summary>

1. **挂单。** 卖家签署出售条款。买家应确认挂单支持付款后自动转让。仅供展示的挂单无法直接结算。
2. **锁单。** 为本次会话启用原子交易，核对铸造编号、标价和费用。完成锁单时，头像仍归原持有人。
3. **复核。** 新版主网原子订单需 6 次确认，旧单可能仍需 21 次。有效锁单的付款截止高度为入块高度加 144。
4. **在应用内付款。** 付款需要单独授权。切勿向挂单地址直接转账。若广播结果不明，应先检查交易记录。区块链重组也可能影响结果。

[订单规则](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MASQUERADE.md#mainnet-z-identity-listings)　 [结算代码](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/src-tauri/src/community/zid/atomic.rs)

</details>

## 打赏与付费置顶

如果 Luna 公开了 Orchard 打赏地址，你可以从她的帖子或主页送出一份谢意。任何人都可以把某个地址填入个人资料，付款前请独立核对收款地址。

帖子可在推广位展示 **6 小时**。下表以 ZMR 为单位，网络手续费和可能产生的替换补偿另计。

| 展示范围 | 标准服务费 | 服务等级 L7 | 服务等级 L10 |
| --- | ---: | ---: | ---: |
| 全站 | 2 | 1.8 | 1.6 |
| 单个板块 | 0.2 | 0.18 | 0.16 |

<details>
<summary><strong>五个席位、竞价补偿和付款期限</strong></summary>

每个区域有五个席位。钱包和社区完成同步后，本人的原创帖获得至少 1 次确认即可申请锁单。新版有效锁单达到 6 次确认后才能复核付款。即使没有抢到席位，锁单的网络手续费也不会退还。实际付款还需要在界面显示的期限内另行授权。

持有符合条件的 Z 身份时，服务等级 L7 对应 96 至 167 个有效小时，L10 对应 480 至 799 个有效小时。其他等级按标准价计费。

竞价替换成功时，原作者会收到相当于原服务费全额的补偿。服务费进入指定金库。读者可以隐藏推广内容，购买席位无法保证实际阅读量。

[置顶规则](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MASQUERADE.md#mainnet-pins)　 [打赏说明](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/TIPPING.md)

</details>

## 工作原理

### 一封信怎样送达

```mermaid
flowchart TD
  A["Ed25519 签名"] --> B["普通邮件"]
  A --> C["HPKE 再加密"]
  B --> D["Orchard 备注分片"]
  C --> D
  D --> E["复核费用与发送"]
  E --> F["扫描、解密与验签"]
  classDef hot fill:#ff782d,stroke:#f6752d,color:#151516,stroke-width:1.5px
  classDef ink fill:#232327,stroke:#59595f,color:#fafafa
  class C,E hot
  class A,B,D,F ink
```

发件人先用 Ed25519 签名。标准 ZMAIL1 邮件将签名后的消息放进 Orchard 屏蔽交易的备注中。启用 HPKE 后，会先对签名邮件再加密，再把密文分片写入备注。收件人的钱包扫描交易、重组分片、解密正文，并通过发件人的公钥检查签名。

<details>
<summary><strong>HPKE、身份指纹与查看密钥的权限</strong></summary>

主网默认关闭 HPKE。双方需使用兼容客户端。在「邮件隐私」中创建独立邮件密钥库，交换带签名的加密名片，通过可信渠道核对完整指纹。写信时勾选「要求 HPKE 加密」。锁定钱包后，本次授权结束。

本版采用 X25519、HKDF-SHA256 和 ChaCha20-Poly1305。Orchard 查看密钥可能暴露普通邮件内容。启用 HPKE 后，读取内层密文还需要独立邮件解密密钥。**本版邮件尚不具备前向保密能力。** 长期解密密钥泄露可能暴露历史邮件。一次性预密钥仍限于测试。

[邮件实现](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet/src/mail_crypto.rs)　 [中文隐私说明](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MAIL-PRIVACY.zh-CN.md)　 [RFC 9180](https://www.rfc-editor.org/rfc/rfc9180.html)

</details>

### 附件与 IPFS

| 分享内容 | 传输方式 | 限制和可见范围 |
| --- | --- | --- |
| 简短文本 | 内嵌在 HPKE 邮件中 | 一份 UTF-8 文本文件，最多 1,536 字节。 |
| 图片缩略图 | 内嵌在 HPKE 邮件中 | 输入图片不超过 4 MiB，转换为最长边不超过 128 像素的静态缩略图。 |
| 较大的私人附件 | 通过 Kubo 加密上传 | 邮件内传递附件引用。主网每次添加或读取附件都需要单独授权。 |
| 公开照片 | 社区使用 IPFS | 每帖最多 9 张图片，其他人可以另存和转发。 |

内嵌附件连同名片、签名和正文合计不得超过 4,096 字节。IPFS 上传可能在发送邮件或发布帖子之前就已完成，取消撰写无法撤回已经上传的副本。网关可以看到请求的内容标识和部分连接信息。

[媒体处理](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/IPFS.md)　 [Markdown 与附件](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/Markdown.md)

### 技术架构

```mermaid
flowchart TD
  A["桌面与安卓界面"] --> B["Tauri 2　 Rust"]
  B --> C["钱包与邮件"]
  B --> D["社区索引"]
  B -.-> I["IPFS 图片"]
  C --> G["Zecnero RPC"]
  D --> G
  W["Web　 Viewer"] --> X["WebAssembly"]
  X --> G
  G --> H["Zecnero 区块链"]
  classDef hot fill:#ff782d,stroke:#f6752d,color:#151516,stroke-width:1.5px
  classDef ink fill:#232327,stroke:#59595f,color:#fafafa
  class G,H hot
  class A,B,C,D,I,W,X ink
```

桌面和 Android 客户端共享 JavaScript 界面，通过 Tauri 2 调用 Rust 后端。原生钱包负责密钥、费用计算、签名和广播。社区读取器独立建立公开事件索引。社区协议专用的 Orchard 接收端采用可公开推导的入账查看密钥，因此所有人都能读取该频道。**请勿向社区协议的专用接收地址转入资金。**

浏览器版采用 WebAssembly。Viewer 可通过 RPC 读取公开区块，也能打开离线公开快照。快照只呈现导出时的数据，导入快照不会重新验证底层链上签名。

[原生客户端](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui)　 [钱包内核](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/zecnero-wallet)　 [网页钱包](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/web-wallet)　 [阅读器](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/release-web)　 [社区协议](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/ZSOCIAL1.md)

## 备份与恢复

**仅凭钱包助记词，无法恢复独立的社区身份和 HPKE 邮件密钥。** 原生客户端的两种加密备份都以 `.zmb` 结尾，请特别留意导出选项。

| 保存的内容 | 可以恢复什么 |
| --- | --- |
| 钱包助记词 | 由这组助记词派生的钱包密钥。单独导入的私钥和本地记录需要另行备份。 |
| 加密备份　 v1 | 钱包、导入的私钥、支持备份的本地邮件数据、联系人、发件箱、黑名单和已经创建的加密 HPKE 密钥库。 |
| 完整备份　 v2 | 在 v1 基础上，增加社区身份、本地社区记录、未公开的成长进度以及支持迁移的只读群聊历史。 |

<details>
<summary><strong>把同一个账号迁移到新设备</strong></summary>

1. 在原设备打开「Z 身份 → 我的身份 → 社区账号与设备」，核对网络和完整社区公钥。
2. 已拥有社区身份并使用可支出钱包时，选择「密钥与备份 → 完整备份」。另存一份到设备之外。原钱包密码、社区密码及独立邮件密码请与备份文件分开保管。
3. 新设备选择相同网络，在空白配置中选择「恢复完整备份」。两个已经创建的账号无法自动合并。
4. 对比两台设备的公钥。同步后检查钱包、邮件和头像，重新配置节点与中继。IPFS 文件需要单独处理。
5. 验证完成后停用旧副本。迁移并不会使旧设备上的密钥失效。历史群聊记录仅供查阅。

[备份实现](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/src-tauri/src/vault.rs)　 [迁移指南](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MASQUERADE.md#backup-and-device-migration)

</details>

## 安全与隐私

主网交易使用真实 ZMR。实验功能尚未经过独立安全审计。

| 使用场景 | 其他人可能看到什么 |
| --- | --- |
| 链上邮件 | 交易 ID、手续费、入块时间和交易结构可能仍然可见。收件人也可以保存明文副本。 |
| 公开活动 | 帖子、个人资料、点赞、关注、回复及它们与公钥之间的关联可能长期保留。应用内删除无法抹除链上副本。 |
| 身份关联 | 公开名片或打赏地址可能使他人将原本独立的身份关联起来。 |
| 网络与设备 | RPC 节点、中继和 IPFS 对等节点可能观察到连接信息。本地公开图片缓存可能反映浏览活动。 |

如发现敏感安全问题，请按照[安全说明](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/zecmail/SECURITY.md)处理，优先使用可用的私密报告渠道。请勿在公开问题中贴出助记词、私钥、钱包文件或私人通信内容。
