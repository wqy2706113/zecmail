# ZecMail Masquerade 安卓 ARM64 测试包

| 项目 | 值 |
| --- | --- |
| 启动器名称 | ZecMail Masquerade TEST |
| 应用标识 | `app.zecmail.masquerade` |
| 版本与版本码 | `0.3.0-alpha.1` · `30001` |
| 钱包内核 | Zecnero 0.4.4，含 ZecMail 钱包与锁单保护改动 |
| 系统与处理器 | Android 7.0（API 24）及以上，ARM64，目标 API 36 |
| 输出文件 | `ZecMail-0.3.0-alpha.1-Android-arm64-TEST.apk` |

**只使用新建的空测试钱包。** 请勿导入真实助记词或私钥，也不要转入真实资产。测试应用与历史修复版具有独立的应用标识和存储空间。两者可以并存，测试应用不会自动迁移旧钱包和社区数据。

每次构建都生成新的一次性签名，构建后删除临时密钥库。不同构建无法直接覆盖安装。**卸载会清除应用私有目录里的钱包、邮件和本地备份。** 保留旧应用，直到确认已将需要的数据另行保存并验证可以恢复。

## 导出与恢复验收

1. 用空钱包创建加密的 `.zmb` 备份。在 Android 系统文件选择器中选择应用目录以外的位置，确认文件存在且大小大于零。妥善保管备份和密码。
2. 在独立的测试环境中选择备份文件并验证恢复。逐项检查取消保存、无写权限、错误密码和损坏文件的提示。取消或写入失败时，请勿把目标位置中的空文件当作备份。
3. 导出邮件公开名片时也会打开系统文件选择器。公开名片 `.json` 只能分享公开资料，不能用来恢复钱包或邮件密钥。两种导出都不要求授予整个存储空间的读写权限。
4. 真机另需验收启动、键盘与系统栏遮挡、锁屏、历史同步、收发、私密附件和交易预览。安卓包使用内嵌界面和 Rust 钱包网络请求，不包含 Windows 版 Kubo。请单独核对依赖 IPFS 的流程。

## 离线检查

在源码根目录并排放置 `release-android/`、`zecnero-wallet-gui/`、`zecnero-wallet/` 和 `zecnerod/vendor/zcash_protocol/`。保留 Android 工程、Gradle wrapper JAR、Cargo.lock 和图标。只需 Python 3.10 或更新版本和 Git，检查时不联网。

```sh
python3 -I -B release-android/build_android.py zecnero-wallet-gui --check
```

脚本在临时副本中应用 [Android 补丁](mobile-v2.patch)，核对 Tauri 和 Gradle 版本、启动器名称、原生文件选择器、备份限制、权限、窗口保护、钱包内核和内嵌界面。检查完成后删除临时副本。此步骤不编译、不签名，也无法验证真机表现。

## 在 Ubuntu 24.04 x64 构建

准备 JDK 17、Rust 1.99.1、cargo-tauri 2.13.1、Android SDK Platform 36、Build Tools 35.0.0 和 NDK 28.2.13676358。先设置 `JAVA_HOME` 和 `ANDROID_HOME`，将 SDK 命令行工具加入 PATH。临时目录路径不能包含空格，输出目录必须为空或尚未创建。首次构建需要联网下载依赖。

```sh
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
rustup target add aarch64-linux-android
bash release-android/build-android.sh zecnero-wallet-gui dist/android
```

脚本检查实际 APK 的版本、应用标识、入口、权限、ARM64 原生库、16 KiB 对齐、JNI 入口、文件选择器 DEX 标记、锁单保护及新界面资源标记。随后验证 APK 签名方案 v2 和 v3，并生成 `SHA256SUMS.txt` 和含测试证书指纹的 `BUILD.txt`。这些检查不代表已执行各项业务流程。脚本不会上传或发布 APK。正式发布应使用独立的长期签名。

可查阅 [Tauri Android 配置](https://v2.tauri.app/reference/config/#androidconfig)、[Android 签名工具](https://developer.android.com/tools/apksigner)、[APK 对齐工具](https://developer.android.com/tools/zipalign) 和 [Gradle 校验值](https://gradle.org/release-checksums/)。
