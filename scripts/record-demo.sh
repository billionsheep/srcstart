#!/usr/bin/env bash
# Capture into a private folder. Inspect the take before copying any media into docs.
source "$(dirname "$0")/common.sh" recording
[[ "$(uname -s)" == Darwin ]] || { echo "ScreenCaptureKit requires macOS." >&2; exit 2; }
export UV_OFFLINE=1
for tool in ffmpeg ffprobe clang; do command -v "$tool" >/dev/null; done
cargo build --release --locked --workspace
clang -Wall -Wextra -Werror -fobjc-arc -mmacosx-version-min=15.0 -framework Cocoa -framework CoreGraphics \
  -framework ScreenCaptureKit -framework QuartzCore -framework AVFoundation \
  -framework CoreMedia scripts/record_windows.m -o "$TEST_ROOT/record-windows"
python3 -u scripts/record_demo.py
echo "Review the original and exported files in $TEST_ROOT"
