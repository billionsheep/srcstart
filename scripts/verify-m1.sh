#!/usr/bin/env bash
source "$(dirname "$0")/common.sh" m1
workspace_checks
cargo build --release --workspace --locked
python3 scripts/check_bundles.py
report
