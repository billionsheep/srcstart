#!/usr/bin/env bash
source "$(dirname "$0")/common.sh" m4
workspace_checks
cargo build --workspace --release --locked
export npm_config_cache="$TEST_ROOT/npm-cache" UV_OFFLINE=1
python3 -u scripts/check_sources.py
python3 -u scripts/check_studio.py
report
