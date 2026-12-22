#!/usr/bin/env bash
source "$(dirname "$0")/common.sh" m3
workspace_checks
cargo build --workspace --release --locked
python3 -u scripts/check_runner.py
report
