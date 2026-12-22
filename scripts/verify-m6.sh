#!/usr/bin/env bash
# Verify a clean release checkout. --staged is only for reviewing the exact next tree.
source "$(dirname "$0")/common.sh" m6
[[ "$(uname -s)" == Darwin ]] || { echo "The window gate needs a macOS desktop." >&2; exit 2; }
[[ $# == 0 || ( $# == 1 && "$1" == --staged ) ]] || { echo "Usage: $0 [--staged]" >&2; exit 2; }
export PYTHONOPTIMIZE=0
mode="${1:-clean}"
checkout() {
  local changes
  changes="$(git status --porcelain=v1 --untracked-files=all)"
  if [[ "$mode" == --staged ]]; then
    git diff --quiet && [[ -z "$(git ls-files --others --exclude-standard)" ]] || {
      echo "Only staged changes allowed" >&2; echo "$changes" >&2; exit 1;
    }
    [[ -n "$changes" ]] || { echo "No staged changes. Run without --staged." >&2; exit 1; }
    git diff --cached --check
  elif [[ -n "$changes" ]]; then
    echo "Expected a clean index and working tree" >&2; echo "$changes" >&2; exit 1
  fi
  git diff --check
}
checkout
tree="$(git write-tree)"
head="$(git rev-parse HEAD)"
clang -Wall -Wextra -Werror -fsyntax-only -fobjc-arc -mmacosx-version-min=15.0 scripts/record_windows.m
python3 -u scripts/check_release.py
# Includes verify-background.sh, M3/M4 native windows, cleanroom, DMG and Studio.
scripts/verify-m5.5.sh
checkout
[[ "$tree" == "$(git write-tree)" && "$head" == "$(git rev-parse HEAD)" ]] || {
  echo "The index or HEAD changed during verification" >&2; exit 1;
}
echo "M6 ${mode#--} verification passed for tree $tree"
report
