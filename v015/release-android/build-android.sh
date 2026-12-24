#!/usr/bin/env bash
set -euo pipefail
umask 077
exec python3 -I -B "$(dirname "$0")/build_android.py" "$@"
