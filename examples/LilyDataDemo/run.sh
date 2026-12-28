#!/usr/bin/env bash
# Local use only. Set LILY_SIGNUP=0 after creating your accounts.
set -euo pipefail
cd "$(dirname "$0")"
umask 077
export LILY_ADDR=127.0.0.1:8787 LILY_DEV_HTTP=1 LILY_SIGNUP=${LILY_SIGNUP:-1}
exec ./build/demo
