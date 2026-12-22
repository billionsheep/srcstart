#!/usr/bin/env bash
source "$(dirname "$0")/common.sh" m5
[[ "$(uname -s)" == Darwin ]] || { echo "The complete gate needs a macOS desktop." >&2; exit 2; }
[[ $# == 0 || ( $# == 1 && "$1" == --record ) ]] || { echo "Usage: $0 [--record]" >&2; exit 2; }

# Use an installed actionlint or verify a pinned copy in the private test cache.
if command -v actionlint >/dev/null; then
  lint="$(command -v actionlint)"
else
  case "$(uname -m)" in
    arm64) arch=arm64; sha=aba9ced2dee8d27fecca3dc7feb1a7f9a52caefa1eb46f3271ea66b6e0e6953f ;;
    x86_64) arch=amd64; sha=5b44c3bc2255115c9b69e30efc0fecdf498fdb63c5d58e17084fd5f16324c644 ;;
    *) exit 2 ;;
  esac
  package="actionlint_1.7.12_darwin_$arch.tar.gz"
  cache="$PWD/.srcstart-test-home/$package"
  if [[ ! -f "$cache" ]]; then
    curl -fsSL --retry 3 --proto '=https' "https://github.com/rhysd/actionlint/releases/download/v1.7.12/$package" -o "$TEST_ROOT/$package"
    echo "$sha  $TEST_ROOT/$package" | shasum -a 256 -c -
    mv "$TEST_ROOT/$package" "$cache"
  fi
  echo "$sha  $cache" | shasum -a 256 -c -
  tar -xzf "$cache" -C "$TEST_ROOT" actionlint
  lint="$TEST_ROOT/actionlint"
fi
"$lint" .github/workflows/*.yml
for script in scripts/*.sh; do bash -n "$script"; done
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
for n in 0 1 2 3 4; do
  echo "=== M$n regression ==="
  "scripts/verify-m$n.sh"
done
echo "=== M5 cleanroom ==="
export UV_OFFLINE=1
python3 -u scripts/check_cleanroom.py
if [[ "${SRCSTART_VERIFY_FRAMEWORKS:-0}" == 1 ]]; then
  echo "=== Registry-backed FastAPI, Flask and Vite projects ==="
  (
    unset UV_OFFLINE
    export npm_config_ignore_scripts=true
    python3 -u scripts/check_frameworks.py
  )
fi
scripts/package-macos.sh "$CARGO_TARGET_DIR/release" "$TEST_ROOT/dist"
python3 scripts/check_readmes.py "$@"
report
