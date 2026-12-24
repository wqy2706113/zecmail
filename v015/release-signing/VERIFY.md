# Zecmail Masquerade release verification

Release downloads use a detached RSA-4096 signature over the exact bytes of `SHA256SUMS.txt` (SHA-256 with PKCS#1 v1.5). The manifest binds every project-supplied download to its filename and contents. GitHub-generated tag archives are outside the manifest. Use the signed `-src.zip` to review or rebuild.

First obtain the [release public key](Zecmail-release-public.pem) and [Android public certificate](Zecmail-Android-cert.pem). Compare their [fingerprints](FINGERPRINTS.txt) with a trusted copy from an independent channel. A checksum and public key from the same compromised download location cannot establish who issued a build.

```sh
openssl pkey -pubin -in Zecmail-release-public.pem -outform DER | openssl dgst -sha256
openssl x509 -in Zecmail-Android-cert.pem -noout -fingerprint -sha256
openssl dgst -sha256 -verify Zecmail-release-public.pem -signature SHA256SUMS.txt.sig SHA256SUMS.txt
```

Stop on any discrepancy. After OpenSSL reports **Verified OK**, use `sha256sum -c SHA256SUMS.txt` on Linux or `shasum -a 256 -c SHA256SUMS.txt` on macOS in a directory containing all listed files. For a single download, compare both its exact filename and its SHA-256 with the authenticated manifest. On Windows, PowerShell provides `Get-FileHash -Algorithm SHA256 -LiteralPath .\Zecmail-Masquerade-0.1.5-Windows-x64.exe`.

## Android

The permanent Android package is `app.zecmail.masquerade.mobile`. The v0.1.5 APK uses the same signing identity as v0.1.4, so it can update v0.1.4 in place. It can coexist with older test-signed apps. Back up and verify wallet, mail and community data before removing any previous app. Verify the installed APK with the Android SDK's apksigner.

```sh
apksigner verify --verbose --print-certs Zecmail-Masquerade-0.1.5-Android-arm64.apk
```

Expect a single signer with the published certificate SHA-256 and successful v2 and v3 signatures. The CI artifact marked unsigned is an intermediate build. The publisher signs locally and checks the signatures, alignment, identity and payload before release. The signing credentials are kept outside Git and GitHub Actions. The manifest signature authenticates desktop and web downloads independently of platform trust stores. Windows does not have Authenticode signing, and macOS apps are ad hoc signed without notarization.

## Reviewing code and traffic

* [Browser WASM build and verification](../wasm-core/BUILD.md)
* [Desktop and Android RPC traffic](../zecnero-wallet-gui/docs/COMMUNITY-RPC.md)
* [Web wallet and Viewer traffic](../release-web/RPC-BUDGET.md)
* [Payment disclosure](../PAYMENTS.md)
