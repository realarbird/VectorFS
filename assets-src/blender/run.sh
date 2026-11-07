#!/usr/bin/env bash
# Headless Blender runner for VectorFS procedural assets.
# Usage:
#   source scripts/env.sh antigravity
#   ./assets-src/blender/run.sh assets-src/aircraft/trainer180/build_exterior.py [-- --render-preview]
#
# Callers running bakes or renders on shared 16 GB development hardware must hold
# the Git-backed `heavy-job` lease for the duration (docs/cloud/COORDINATION.md).

set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "usage: $0 <script.py> [-- script-args...]" >&2
  exit 2
fi

SCRIPT_PATH="$1"
shift

if [[ "${1:-}" == "--" ]]; then
  shift
fi

if [[ -z "${BLENDER:-}" ]]; then
  echo "error: BLENDER is not set. Run 'source scripts/env.sh <lane>' first." >&2
  exit 1
fi

if [[ ! -x "$BLENDER" ]]; then
  echo "error: BLENDER binary is not executable at '$BLENDER'." >&2
  exit 1
fi

if [[ -z "${VFS_ASSETS_OUT:-}" ]]; then
  echo "error: VFS_ASSETS_OUT is not set. Run 'source scripts/env.sh <lane>' first." >&2
  exit 1
fi

if [[ ! -f "$SCRIPT_PATH" ]]; then
  echo "error: Python script not found: '$SCRIPT_PATH'" >&2
  exit 1
fi

mkdir -p "$VFS_ASSETS_OUT"
export PYTHONDONTWRITEBYTECODE=1

exec "$BLENDER" \
  --background \
  --factory-startup \
  --python-exit-code 1 \
  --python "$SCRIPT_PATH" \
  -- "$@"
