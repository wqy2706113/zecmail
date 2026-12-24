# Invoked using /bin/sh -c. Inputs are a pinned digest, operation and
# environment selected by the compiled launcher, never WebView parameters.
set -eu
umask 077
PATH=/usr/bin:/bin:/usr/sbin:/sbin
export PATH
[ "$(id -u)" -ne 0 ] || exit 40
[ "$1" != "" ] || exit 41
case "$3" in
  main) dir="$HOME/.zecmail-node-v1"; rpc=38732; p2p=38733 ;;
  check-[a-f0-9]*) dir="$HOME/.zecmail-node-$3"; rpc=39732; p2p=39733 ;;
  *) exit 41 ;;
esac
case "$dir" in /*) ;; *) exit 41 ;; esac
[ ! -L "$dir" ] || exit 41
if [ ! -d "$dir" ]; then mkdir -m 700 "$dir" || exit 41; fi
cd "$dir"
if [ "$(uname -s)" = Darwin ]; then
  [ "$(stat -f '%u:%Lp' .)" = "$(id -u):700" ] || exit 41
  sha() { /usr/bin/shasum -a 256 "$1" | cut -d' ' -f1; }
else
  [ "$(stat -c '%u:%a' .)" = "$(id -u):700" ] || exit 41
  sha() { /usr/bin/sha256sum "$1" | cut -d' ' -f1; }
fi
exe="./zecnerod-$1"
if [ "$2" = install ]; then
  if [ "$3" = main ]; then
    free=$(df -Pk . | awk 'END{print $4}')
    if [ -d state ]; then min=2097152; else min=20971520; fi
    [ "$free" -ge "$min" ] || exit 42
  fi
  if [ -f "$exe" ] && [ ! -L "$exe" ] && [ "$(sha "$exe")" = "$1" ]; then exit 0; fi
  tmp=$(mktemp ./install.XXXXXXXX)
  trap 'if [ -f "$tmp" ]; then unlink "$tmp"; fi' EXIT
  cat > "$tmp"
  [ "$(sha "$tmp")" = "$1" ] || exit 43
  chmod 700 "$tmp"
  mv -f "$tmp" "$exe"
  exit 0
fi
[ "$2" = start ] || exit 41
[ ! -L "$exe" ] && [ -x "$exe" ] && [ "$(sha "$exe")" = "$1" ] || exit 43
if [ "$(uname -s)" != Darwin ]; then
  exec 9>node.lock
  flock -n 9 || exit 46
fi
"$exe" --version 2>/dev/null | grep -Eq '^zecnerod 1\.0\.1($| )' || exit 44
mkdir -p rpc state peers
cat > main.toml <<EOF
[network]
network = "Mainnet"
listen_addr = "127.0.0.1:$p2p"
cache_dir = "./peers"
[rpc]
listen_addr = "127.0.0.1:$rpc"
enable_cookie_auth = true
cookie_dir = "./rpc"
[state]
cache_dir = "./state"
EOF
"$exe" -c main.toml check-config >/dev/null 2>&1 || exit 45
cfg=main.toml
if [ "$3" != main ]; then
  cfg=test.toml
  cat > test.toml <<EOF
[network]
network = "Regtest"
listen_addr = "127.0.0.1:$p2p"
initial_mainnet_peers = []
initial_testnet_peers = []
cache_dir = false
[network.testnet_parameters]
should_allow_unshielded_coinbase_spends = false
[network.testnet_parameters.activation_heights]
NU6 = 1
"NU6.2" = 1
"NU6.3" = 1
[rpc]
listen_addr = "127.0.0.1:$rpc"
enable_cookie_auth = true
cookie_dir = "./rpc"
[state]
cache_dir = "./state"
EOF
  "$exe" -c "$cfg" check-config >/dev/null 2>&1 || exit 45
fi
[ ! -f ./rpc/.cookie ] || unlink ./rpc/.cookie
"$exe" -c "$cfg" start </dev/null >node.log 2>&1 &
pid=$!
stop() {
  trap - EXIT HUP TERM INT
  kill -TERM "$pid" 2>/dev/null || :
  wait "$pid" || :
}
trap stop EXIT HUP TERM INT
# Only the owned child is stopped. stdin EOF also covers a crashed GUI.
announced=0
while IFS= read -r request; do
  [ "$request" = check ] || break
  kill -0 "$pid" 2>/dev/null || exit 47
  if [ "$announced" = 0 ] && [ -s rpc/.cookie ]; then
    printf 'cookie '
    cat rpc/.cookie
    printf '\n'
    announced=1
  fi
done
stop
