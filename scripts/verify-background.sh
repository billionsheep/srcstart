#!/usr/bin/env bash
# Local checks that never open a native window, activate Studio or mount a disk image.
source "$(dirname "$0")/common.sh" background
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
for n in 0 1 2; do
  echo "=== M$n background regression ==="
  "scripts/verify-m$n.sh"
done
echo "Background checks passed. Native window tests are separate."
report
