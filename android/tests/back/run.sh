#!/usr/bin/env bash
set -eu
D="$(cd "$(dirname "$0")" && pwd)"
export QA_ROOT="$(cd "$D/../../.." && pwd)"
export PYTHONDONTWRITEBYTECODE=1 SLINT_BACKEND=headless QA_MCP_PORT=33283 NO_PROXY=127.0.0.1 QA_COLLECTION=1 QA_ROUTE_LOG=0 QA_MOTION=0 QA_PLAY=0
unset HTTP_PROXY HTTPS_PROXY ALL_PROXY http_proxy https_proxy all_proxy
python "$D/back-fixture.py" > "$D/back-fixture.log" 2>&1 & p=$!
trap 'kill "$p" 2>/dev/null || true' EXIT
sleep 1
python "$D/back-smoke.py"
