# Source this from any VectorFS checkout or lane worktree: `source scripts/env.sh [lane]`.
# Uses the workspace-local Rust toolchain in the main checkout and puts build output on the external drive.

VFS_MAIN="/Users/ayanraj/Documents/VectorFS"
VFS_DRIVE="/Volumes/VectorFS"
VFS_LANE="${1:-${VFS_LANE:-lead}}"

export CARGO_HOME="$VFS_MAIN/.cache/cargo"
export RUSTUP_HOME="$VFS_MAIN/.cache/rustup"
export PATH="$CARGO_HOME/bin:$PATH"
export CARGO_BUILD_JOBS=4
export VFS_LANE

if [ -d "$VFS_DRIVE" ]; then
  export CARGO_TARGET_DIR="$VFS_DRIVE/target/$VFS_LANE"
  export VFS_CACHE="$VFS_DRIVE/cache"
  export VFS_ASSETS_OUT="$VFS_DRIVE/assets-out"
  export BLENDER="$VFS_DRIVE/Applications/Blender.app/Contents/MacOS/Blender"
else
  echo "VectorFS drive image is not mounted. Run: hdiutil attach /Volumes/Untitled/VectorFS.sparsebundle" >&2
fi
