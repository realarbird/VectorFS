#!/usr/bin/env bash
# Install no agent credentials or agents. Run inside the desired code clone.
set -euo pipefail
cd "$(dirname "$0")/../.."
lane="${1:-codex}"
if [[ "$lane" != codex && "$lane" != claude && "$lane" != antigravity ]]; then
  echo 'usage: bash scripts/cloud/bootstrap.sh codex|claude|antigravity [--system-deps] [--web]' >&2
  exit 2
fi
shift || true
web=false
for option in "$@"; do
  case "$option" in
    --system-deps)
      if [[ "$(uname -s)" != Linux ]] || ! command -v apt-get >/dev/null; then
        echo '--system-deps supports Debian/Ubuntu; install platform SDKs separately.' >&2; exit 1
      fi
      sudo apt-get update
      sudo apt-get install -y build-essential pkg-config libasound2-dev libudev-dev libx11-dev \
        libxkbcommon-dev libwayland-dev libvulkan1 mesa-vulkan-drivers python3 git ca-certificates
      ;;
    --web) web=true ;;
    *) echo "Unknown option: $option" >&2; exit 2 ;;
  esac
done
command -v python3 >/dev/null
command -v git >/dev/null
if ! command -v rustup >/dev/null; then
  echo 'Install Rust using your cloud image or https://rustup.rs, then rerun.' >&2
  exit 1
fi
rustup toolchain install 1.99.1 --profile minimal --component rustfmt,clippy
source scripts/env.sh "$lane"
mkdir -p "$CARGO_TARGET_DIR" "$VFS_CACHE" "$VFS_ASSETS_OUT"
cargo fetch --locked
if "$web"; then
  # The archived web path is optional; the native project needs no npm install.
  command -v npm >/dev/null
  npm ci --ignore-scripts
fi
printf 'Ready for %s. In each new shell: source scripts/env.sh %s\n' "$lane" "$lane"
printf 'Read docs/cloud/START-HERE.md, then: python3 scripts/agent_bus.py --agent %s inbox\n' "$lane"
