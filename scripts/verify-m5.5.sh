#!/usr/bin/env bash
# The complete Mac regression includes the offline cache gate and signed recipes.
source "$(dirname "$0")/common.sh" m55
scripts/verify-m5.sh "$@"
export UV_OFFLINE=1
python3 -u scripts/check_studio_actions.py
report
