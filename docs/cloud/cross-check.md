# Cross-checking Windows and macOS from Linux

`scripts/cloud/cross-check.sh` runs the CI verify's lint step,
`cargo clippy --workspace --all-targets --locked -- -D warnings`, for `x86_64-pc-windows-msvc`
and `aarch64-apple-darwin` from a Linux host. It catches code that fails to compile, or that
clippy denies, only on those platforms: `cfg(windows)` and `cfg(target_os = "macos")` code, and
platform APIs of the dependencies. It links nothing and runs nothing, so it is not the CI result:
no tests, no GPU smoke, and no check that native libraries and Apple
frameworks the code links against (`#[link]`, `-framework`) are there.

It exists because GitHub Actions has started no job for this repository since early November
2026: the last successful run was on 4 November, and every failed run checked, from 5 November
to main's `0defc8c` on 7 December, failed in seconds with the annotation "The job was not
started because recent account payments have failed or your spending limit needs to be
increased" (the account's Billing & plans settings). Until that changes, this and the Windows
VM recipe (`windows-vm.md`, untested) are the only checks of those platforms besides the user's
Mac.

## Running it

Once per machine:

```sh
rustup target add x86_64-pc-windows-msvc aarch64-apple-darwin
```

Then, from the checkout (with `scripts/env.sh` sourced):

```sh
bash scripts/cloud/cross-check.sh
```

It needs LLVM 18's `clang`, `clang-cl`, `llvm-lib` and `llvm-ar` (`/usr/lib/llvm-18/bin` on the
cloud image; `LLVM_BIN` overrides). It builds into `VFS_CROSS_TARGET_DIR`, or
`.cache/cross-target`, never the primary target directory, so it can run beside a verify (it
shares the CPU). It ignores `CARGO_TARGET_DIR`, which `scripts/env.sh` sets to the primary target
directory. A cold run takes about 15 minutes on the cloud VM; a warm one a minute or two.

The only C among the dependencies is ring's (rustls's). There are no Windows or Apple headers on
Linux, so ring builds in its cross-building mode, `RING_CORE_NOSTDLIBINC`, with clang-cl or
clang, against two stub headers the script writes: `stdlib.h` declaring `_byteswap_ulong` for
MSVC, and `TargetConditionals.h` for Apple. ring's objects are never linked.

## Results

- 7 December 2026, Claude's lane at `26c5f8b` (which contains main `0defc8c`): both targets
  clean, all 14 crates with their tests. A `compile_error!` under `cfg(target_os = "windows")`
  and an out-of-range literal under `cfg(target_os = "macos")` in `vfs-app` each failed their
  target, and the script exited 1.
- 8 December 2026, Claude's lane at `044b29f` (`22da148`, whose tree main's merge `5820ba2`
  has, then M7 steps 2a, 2b and 3 with point 5's fix): both targets clean, the whole workspace with its tests (Windows 2 min 40 s,
  macOS 1 min 51 s, from a cold target directory), exit 0.
- 9 December 2026, Claude's lane at `47682c7` (main `4e1b2b7`, then the pre-review's fixes and
  the replay's re-check after a wait for terrain): both targets clean, the whole workspace with
  its tests (Windows 1 min 52 s, macOS 1 min 27 s of checking, from a cold target directory),
  exit 0.
- 10 December 2026, Claude's lane at `65ac45d1`. That is main `92966b7` ((f), the gear plane),
  then A1 with its pre-review's fixes. Both targets were clean for the whole workspace with its
  tests (Windows 1 min 50 s, macOS 1 min 22 s of checking), exit 0.
- 10 December 2026, Claude's lane at `673d02cb`: main `51a8519` (step 4, admission by identity,
  and the replay gate's revision), then A1 and docs. Both targets clean, the whole workspace
  with its tests (Windows 39 s, macOS 36 s of checking, warm), exit 0.
- 22 December 2026, a trial merge of the lane, the lead's M7 branch and Claude2's (`8d3bdd02`): **both targets
  failed** in `vfs-sim`'s tests. A test compiled only on x86_64 Linux left an import and a constant unused. With the
  fix (`5e818eed`, merged as `639b23a6`): both clean, all 15 crates with their tests, exit 0.
