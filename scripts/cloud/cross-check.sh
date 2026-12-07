#!/usr/bin/env bash
# Type-checks and lints the workspace for Windows (x86_64-pc-windows-msvc) and macOS
# (aarch64-apple-darwin) from a Linux host, as the CI's `cargo xtask verify` would lint them.
# Nothing is linked or run: no tests, no GPU smoke. It catches what fails to compile, or what
# clippy denies, only on another platform (`cfg(windows)` and `cfg(target_os = "macos")` code,
# their dependencies' APIs). See docs/cloud/cross-check.md.
#
#   cross-check.sh [TARGET...]   default: both targets
#
# Needs the targets' standard libraries (`rustup target add x86_64-pc-windows-msvc
# aarch64-apple-darwin`) and LLVM 18's clang, clang-cl, llvm-lib and llvm-ar. The only C in the
# workspace's dependencies is ring's; with no Windows or Apple headers here it builds in its
# own cross-building mode (RING_CORE_NOSTDLIBINC) against the two stub headers below. Its objects
# are never linked, so the stubs only need to declare what it uses.
# Builds into VFS_CROSS_TARGET_DIR if set, else .cache/cross-target, never the primary target
# directory. It ignores CARGO_TARGET_DIR, which scripts/env.sh sets to the primary one.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
llvm="${LLVM_BIN:-/usr/lib/llvm-18/bin}"
export CARGO_TARGET_DIR="${VFS_CROSS_TARGET_DIR:-$root/.cache/cross-target}"
stubs="$CARGO_TARGET_DIR/cross-stubs"
mkdir -p "$stubs/msvc" "$stubs/apple"
# ring includes stdlib.h under MSVC only for _byteswap_ulong.
printf '#pragma once\nunsigned long __cdecl _byteswap_ulong(unsigned long);\n' > "$stubs/msvc/stdlib.h"
# ring includes TargetConditionals.h on Apple targets to tell macOS from iOS.
printf '#pragma once\n#define TARGET_OS_MAC 1\n#define TARGET_OS_OSX 1\n#define TARGET_OS_IPHONE 0\n' \
    > "$stubs/apple/TargetConditionals.h"

targets=("$@")
[ ${#targets[@]} -gt 0 ] || targets=(x86_64-pc-windows-msvc aarch64-apple-darwin)
status=0
for target in "${targets[@]}"; do
    var="${target//-/_}"
    case "$target" in
        *-windows-msvc)
            export "CC_$var=$llvm/clang-cl" "AR_$var=$llvm/llvm-lib"
            export "CFLAGS_$var=-DRING_CORE_NOSTDLIBINC -I$stubs/msvc"
            ;;
        *-apple-darwin)
            export "CC_$var=$llvm/clang" "AR_$var=$llvm/llvm-ar"
            export "CFLAGS_$var=--target=$target -nostdlibinc -DRING_CORE_NOSTDLIBINC -I$stubs/apple"
            ;;
        *) echo "cross-check: no recipe for $target" >&2; exit 2 ;;
    esac
    echo "== $target"
    if (cd "$root" && cargo clippy --workspace --all-targets --locked --target "$target" -- -D warnings); then
        echo "== $target: clean"
    else
        echo "== $target: FAILED" >&2
        status=1
    fi
done
exit $status
