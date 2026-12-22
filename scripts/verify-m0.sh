#!/usr/bin/env bash
source "$(dirname "$0")/common.sh" m0
cargo build --workspace --locked
workspace_checks
python3 scripts/check_fixtures.py
report debug
