# Source from Bash or Zsh: `source scripts/env.sh codex` (or claude/antigravity).
# Cloud machines need no Mac-specific paths. Explicit environment paths win.
if [ -n "${BASH_VERSION:-}" ]; then
  _vfs_env_file="${BASH_SOURCE[0]}"
elif [ -n "${ZSH_VERSION:-}" ]; then
  _vfs_env_file="${(%):-%N}"
else
  echo "scripts/env.sh must be sourced from Bash or Zsh" >&2
  return 1
fi
_vfs_source_root="$(cd -- "$(dirname -- "$_vfs_env_file")/.." && pwd -P)"
_vfs_common_dir="$(git -C "$_vfs_source_root" rev-parse --path-format=absolute --git-common-dir)"
VFS_MAIN="${VFS_MAIN:-$(dirname -- "$_vfs_common_dir")}"
VFS_LANE="${1:-${VFS_LANE:-lead}}"
case "$VFS_LANE" in
  *[!a-zA-Z0-9_-]*|'') echo "Invalid VectorFS lane name" >&2; return 1 ;;
esac
if [ -z "${CARGO_HOME:-}" ] && [ -x "$VFS_MAIN/.cache/cargo/bin/rustup" ]; then
  CARGO_HOME="$VFS_MAIN/.cache/cargo"
fi
if [ -z "${RUSTUP_HOME:-}" ] && [ -d "$VFS_MAIN/.cache/rustup/toolchains" ]; then
  RUSTUP_HOME="$VFS_MAIN/.cache/rustup"
fi
if [ -n "${CARGO_HOME:-}" ]; then
  export CARGO_HOME
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if [ -n "${RUSTUP_HOME:-}" ]; then export RUSTUP_HOME; fi
if [ -z "${VFS_STORAGE_ROOT:-}" ]; then
  if [ -d /Volumes/VectorFS ]; then
    VFS_STORAGE_ROOT=/Volumes/VectorFS
  else
    VFS_STORAGE_ROOT="$_vfs_source_root/.cache/runtime"
  fi
fi
export VFS_STORAGE_ROOT VFS_MAIN VFS_LANE
export CARGO_BUILD_JOBS=4
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$VFS_STORAGE_ROOT/target/$VFS_LANE}"
export VFS_CACHE="${VFS_CACHE:-$VFS_STORAGE_ROOT/cache}"
export VFS_ASSETS_OUT="${VFS_ASSETS_OUT:-$VFS_STORAGE_ROOT/assets-out}"
if [ -z "${BLENDER:-}" ]; then
  if [ -x /Volumes/VectorFS/Applications/Blender.app/Contents/MacOS/Blender ]; then
    BLENDER=/Volumes/VectorFS/Applications/Blender.app/Contents/MacOS/Blender
  else
    BLENDER="$(command -v blender || true)"
  fi
fi
export BLENDER
unset _vfs_env_file _vfs_source_root _vfs_common_dir
