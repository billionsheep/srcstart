# Shared by the real-system gates. Give every invocation a fresh private root.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
mkdir -p .srcstart-test-home
TEST_ROOT="$(mktemp -d "$PWD/.srcstart-test-home/$1.XXXXXXXX")"
export TEST_ROOT
export SRCSTART_HOME="$TEST_ROOT/home" SRCSTART_APPS_DIR="$TEST_ROOT/Applications"
export PYTHONDONTWRITEBYTECODE=1 UV_PYTHON_DOWNLOADS=never
export CARGO_TARGET_DIR="$PWD/target"
export PATH="$CARGO_TARGET_DIR/release:$PATH"
mkdir -p "$SRCSTART_HOME" "$SRCSTART_APPS_DIR" "$TEST_ROOT/profile"
export CFFIXED_USER_HOME="$TEST_ROOT/profile"
export npm_config_cache="$TEST_ROOT/npm-cache"
echo "$1 sandbox: $TEST_ROOT"
started=$(python3 -c 'import time;print(time.time())')
workspace_checks() {
  cargo check --workspace --locked
  cargo test --workspace --locked -- --nocapture
}
report() {
  python3 - "$started" "${1:-release}" <<'PY'
import os, sys, time
from pathlib import Path
for name in ["srcstart", "srcstart-runner"]:
    binary = Path(os.environ["CARGO_TARGET_DIR"]) / sys.argv[2] / name
    print(binary, binary.stat().st_size, "bytes")
print(f"gate elapsed {time.time()-float(sys.argv[1]):.3f}s")
PY
}
