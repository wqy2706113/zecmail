#!/usr/bin/env bash
# Linux x86-64 host, Android NDK r28c. Cross-build only. Never run a miner here.
set -euo pipefail
umask 022
export LC_ALL=C
: "${NDK_HOME:?set NDK_HOME to the Android NDK 28.2.13676358 root}"
[[ $# == 1 && "$1" = /* && ! -e "$1" ]] || { echo 'Pass one new absolute output directory' >&2; exit 2; }
here="$(cd "$(dirname "$0")" && pwd)"
out="$1"
mkdir -p "$out"
tmp="$(mktemp -d "$out/build.XXXXXXXX")"
deps="$tmp/deps"
dist="$tmp/source"
mkdir "$deps" "$dist" "$tmp/uv" "$tmp/openssl" "$tmp/xmrig"
export ANDROID_NDK_ROOT="$NDK_HOME" ANDROID_NDK="$NDK_HOME"
bin="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
test -x "$bin/aarch64-linux-android24-clang"
grep -Eq '^Pkg.Revision *= *28\.2\.13676358' "$NDK_HOME/source.properties"
fetch() {
  local name="$1" sha="$2" url="$3"
  if [[ -f "$here/$name" ]]; then
    cp "$here/$name" "$dist/$name"
  else
    curl --fail --location --silent --show-error --proto '=https' --proto-redir '=https' \
      --connect-timeout 25 --max-time 300 --retry 3 --retry-all-errors "$url" -o "$dist/$name"
  fi
  printf '%s  %s\n' "$sha" "$dist/$name" | sha256sum -c -
}
commit=c0c92364c96a261e087752a66787feb4445cf0e1
fetch libuv-v1.53.0.tar.gz cb0d6dd2128d5a95bd242c6cc982a24fe608fa93da57b6b4ec763b0018c53e64 \
  https://dist.libuv.org/dist/v1.53.0/libuv-v1.53.0.tar.gz
fetch openssl-3.5.10.tar.gz 809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03 \
  https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz
if [[ -d "$here/xmrig-zecnero" ]]; then
  # Rebuilding the exact source distribution offline.
  (cd "$here" && sha256sum --quiet -c SOURCE-SHA256SUMS.txt)
  cp -R "$here/xmrig-zecnero" "$dist/xmrig-zecnero"
else
  fetch xmrig.tar.gz 19551c560dd677c981176de057663e083282049beb2c03c8e892dafb9a18bd03 \
    "https://gitlab.com/zecnero/xmrig-zecnero/-/archive/$commit/xmrig-zecnero-$commit.tar.gz"
  mv "$dist/xmrig.tar.gz" "$tmp/xmrig.tar.gz"
  mkdir "$dist/xmrig-zecnero"
  # The stock release also contains an unrelated Windows driver. Omit it.
  tar xzf "$tmp/xmrig.tar.gz" --exclude='*/bin/WinRing0*' --strip-components=1 -C "$dist/xmrig-zecnero"
fi
test ! -e "$dist/xmrig-zecnero/bin/WinRing0/WinRing0x64.sys"
tar xzf "$dist/libuv-v1.53.0.tar.gz" --strip-components=1 -C "$tmp/uv"
tar xzf "$dist/openssl-3.5.10.tar.gz" --strip-components=1 -C "$tmp/openssl"
cp -R "$dist/xmrig-zecnero/." "$tmp/xmrig/"
python3 -I -B "$here/adapt.py" "$tmp/xmrig"
common=(-DCMAKE_TOOLCHAIN_FILE="$NDK_HOME/build/cmake/android.toolchain.cmake"
  -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-24 -DANDROID_STL=c++_static
  -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON -DCMAKE_POSITION_INDEPENDENT_CODE=ON
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.10)
cmake -S "$tmp/uv" -B "$tmp/uv-build" "${common[@]}" -DBUILD_TESTING=OFF -DLIBUV_BUILD_SHARED=OFF
cmake --build "$tmp/uv-build" --target uv_a --parallel 3
(
  export PATH="$bin:$PATH"
  cd "$tmp/openssl"
  ./Configure android-arm64 -D__ANDROID_API__=24 -fPIC no-shared no-tests no-module no-engine no-dso \
    --prefix="$deps" --libdir=lib
  make -j3 build_libs > "$tmp/openssl-build.log" || { tail -n 40 "$tmp/openssl-build.log"; exit 1; }
)
cmake -S "$tmp/xmrig" -B "$tmp/xmrig-build" "${common[@]}" \
  -DARM_V8=ON -DWITH_RANDOMX=ON -DWITH_ARGON2=ON -DWITH_SECURE_JIT=ON -DWITH_TLS=ON \
  -DWITH_ASM=OFF -DWITH_HWLOC=OFF -DWITH_HTTP=OFF -DWITH_BENCHMARK=OFF \
  -DWITH_OPENCL=OFF -DWITH_CUDA=OFF -DWITH_MSR=OFF -DWITH_DMI=OFF \
  -DWITH_ENV_VARS=OFF -DWITH_EMBEDDED_CONFIG=OFF -DWITH_KAWPOW=OFF -DWITH_GHOSTRIDER=OFF \
  -DUV_INCLUDE_DIR="$tmp/uv/include" -DUV_LIBRARY="$tmp/uv-build/libuv.a" \
  -DOPENSSL_USE_STATIC_LIBS=ON -DOPENSSL_INCLUDE_DIR="$tmp/openssl/include" \
  -DOPENSSL_SSL_LIBRARY="$tmp/openssl/libssl.a" -DOPENSSL_CRYPTO_LIBRARY="$tmp/openssl/libcrypto.a" \
  -DCMAKE_EXE_LINKER_FLAGS="-pie -Wl,-z,relro,-z,now,-z,noexecstack,-z,max-page-size=16384"
cmake --build "$tmp/xmrig-build" --target xmrig --parallel 3
exe="$out/libzecmailminer.so"
install -m 755 "$tmp/xmrig-build/xmrig-zecnero" "$exe"
python3 -I -B "$here/verify.py" "$exe"
"$bin/llvm-readelf" --wide -d "$exe" > "$tmp/dynamic"
grep -F '(NEEDED)' "$tmp/dynamic"
if grep -F '(NEEDED)' "$tmp/dynamic" | grep -Ev 'Shared library: \[lib(c|dl|log|m|android)\.so\]'; then
  echo 'Unexpected dynamic library' >&2
  exit 1
fi
if grep -Eq '\((TEXTREL|RPATH|RUNPATH)\)' "$tmp/dynamic"; then exit 1; fi
cp "$here/"{build.sh,android_main.h,adapt.py,verify.py,README.md} "$dist/"
(
  cd "$tmp"
  {
    echo "Zecmail Masquerade for Android. Foreground CPU mining component."
    echo "xmrig-zecnero 6.26.0-zmr $commit (GPL-3.0-or-later)"
    echo "Zecmail Android changes 2026-12-28. See adapt.py and android_main.h."
    echo "libuv 1.53.0 and OpenSSL 3.5.10. See README.md for source and build instructions."
    for file in xmrig/LICENSE uv/LICENSE uv/LICENSE-extra openssl/LICENSE.txt \
        xmrig/src/3rdparty/{argon2/LICENSE,epee/LICENSE.txt,fmt/LICENSE.rst,rapidjson/license.txt}; do
      printf '\n\n--- %s ---\n' "$file"
      cat "$file"
    done
    printf '\n\n--- RandomX ---\n'
    sed -n '1,/\*\//p' xmrig/src/crypto/randomx/randomx.cpp
  } > "$out/LICENSES.txt"
  cp "$out/LICENSES.txt" "$dist/"
  cd "$dist"
  find . -type f ! -name SOURCE-SHA256SUMS.txt -print0 | sort -z | xargs -0 sha256sum > SOURCE-SHA256SUMS.txt
  tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -czf "$out/Zecmail-Android-Miner-Sources.tar.gz" .
)
sha256sum "$exe" "$out/LICENSES.txt" "$out/Zecmail-Android-Miner-Sources.tar.gz"
