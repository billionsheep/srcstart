#!/usr/bin/env bash
source "$(dirname "$0")/common.sh" m2
workspace_checks
cargo build --workspace --release --locked
export UV_OFFLINE=1 npm_config_cache="$TEST_ROOT/npm-cache"
python3 -u scripts/check_supervisor.py
python3 -u scripts/check_python_cache.py
report
