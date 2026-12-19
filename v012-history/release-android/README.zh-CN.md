# ZecMail V2 安卓 ARM64 测试包构建

本目录包含构建脚本和源码补丁。脚本使用原生 Tauri Android 工程、Rust 钱包与随包的本地界面。钱包网络请求由 Rust 执行。安卓包没有内置 Windows 版 Kubo。

## 构建

仓库根目录应并排放置 `release-android/`、`zecnero-wallet-gui/`、`zecnero-wallet/`、`zecnerod/vendor/zcash_protocol/`。保留 Android Gradle wrapper JAR、Cargo.lock 和项目图标。先运行以下命令检查源码。检查只需 Python 3.10 以上和 Git，不联网。

```sh
python3 release-android/build_android.py zecnero-wallet-gui --check
```

在 Ubuntu 24.04 x64 构建机上使用 JDK 17、Rust 1.99.1、cargo-tauri 2.13.1、Android SDK Platform 36、Build Tools 35.0.0 和 NDK 28.2.13676358。设置 `JAVA_HOME`、`ANDROID_HOME` 并将 SDK 命令行工具加入 PATH。可按 [重建工作流](../docs/rebuild-012.yml) 中的 Android 步骤准备 SDK。

```sh
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
rustup target add aarch64-linux-android
bash release-android/build-android.sh zecnero-wallet-gui dist/android
```

构建使用隔离副本，自动应用 [mobile-v2.patch](mobile-v2.patch)，不需要手动修改原项目。首次构建会下载 Rust 和 Gradle 依赖。输出目录必须为空。构建会检查 Android 应用标识、权限、原生 ELF 架构和对齐、JNI 入口、V2 处理代码、备份和调试标志、签名及文件摘要。

## 测试范围与签名

- 使用单独的测试签名和应用标识。可与旧测试版并存，不会自动读取旧版钱包或社区数据。请保留旧版和备份。应用标识为 `app.zecmail.history2`。最低系统 Android 7.0，处理器 ARM64。安装包名为 `ZecMail-0.1.2-History1-Android-arm64-TEST.apk`。安装前应核对发布页的 `SHA256SUMS.txt` 。本地构建还会生成含签名证书指纹的 `BUILD.txt`。
- 每次构建在临时目录生成一次性测试证书。构建完成后删除私钥。新的测试包无法覆盖安装在已有测试包上。卸载会删除本机数据，先确认测试钱包与邮件身份已经另行备份。
- 此包用于验收。建议使用新建的空钱包，避免导入真实助记词。真机需另验收启动、屏幕安全区域、中英文输入、锁屏、恢复、同步、收发与交易确认。源码校验不覆盖编译、安装或真机测试。
- 正式发布应使用独立应用标识和受控的长期签名，发布密钥不应进入此测试流程。签名前对齐 APK，再用 Android SDK 校验。[Android 签名工具](https://developer.android.com/tools/apksigner) [Android 对齐工具](https://developer.android.com/tools/zipalign)
- Gradle 文件与校验值可在官方发布页核对。构建补丁按 AGP 8.11 和 Gradle 8.14 选择 Kotlin 2.2.21。[Gradle 校验值](https://gradle.org/release-checksums/) [Kotlin 构建兼容表](https://kotlinlang.org/docs/gradle-configure-project.html) [Tauri Android 构建命令](https://v2.tauri.app/reference/cli/#android-build)
