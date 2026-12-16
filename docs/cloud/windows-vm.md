# Windows verify in a codespace

This runs the Windows CI job's checks, `cargo xtask verify` and then `vectorfs --smoke`, in a
Windows 11 virtual machine inside a GitHub codespace. It exists because GitHub Actions stopped
running jobs for this repository after 6 November 2026. Since 16 December 2026 CI runs only on manual
dispatch (`.github/workflows/ci.yml`). For a quick compile-and-lint check of Windows and macOS
from Linux, without tests or the smoke, see `cross-check.md`.

**It is untested.** It was written in a cloud session without KVM, so no Windows VM has booted
from it yet. The first run is what tests it; report what fails.

## What it can and cannot show

- The VM has no GPU. wgpu finds only Windows' software adapter (WARP), as on the GitHub Windows
  runners. A pass is the old Windows CI result, not Windows hardware rendering or performance.
- Nothing runs on push. Someone opens the codespace and runs the steps below.
- macOS cannot run in a codespace. Metal results still need a Mac or Actions' macOS runner.
- The VM is [dockur/windows](https://github.com/dockur/windows) 6.06. It downloads Windows 11 Pro
  from Microsoft and installs it unactivated. Its README: "You are responsible for ensuring that
  you have a valid Windows license and that your use complies with Microsoft's licensing terms."
- Codespaces bill core-hours and storage on the account that owns the codespace. The dev container
  asks for 8 cores, 32 GB of memory and 64 GB of disk. A first run installs Windows, the build
  tools and Rust, then builds the workspace cold, so expect it to take hours. Stop the codespace
  when done; delete it to stop paying for its storage.

## Steps

1. Create a codespace on `realarbird/VectorFS`: **Code**, **Codespaces**, **...**, **New with
   options**, then pick the dev container configuration **VectorFS Windows VM (needs KVM)** and an
   8-core machine.
2. In its terminal, check for hardware virtualization:

   ```sh
   bash scripts/cloud/windows-vm.sh check
   ```

   It must report `/dev/kvm`. GitHub does not document whether codespaces offer it. If it says
   there is no `/dev/kvm`, nothing below will work: delete the codespace.
3. Start the VM and wait for its SSH server. The first start downloads about 8 GB and installs
   Windows. The forwarded port 8006 shows its screen in a browser.

   ```sh
   bash scripts/cloud/windows-vm.sh up
   ```

4. Install the Visual Studio 2022 Build Tools (C++ workload) and Rust 1.99.1 in the VM, once:

   ```sh
   bash scripts/cloud/windows-vm.sh provision
   ```

5. Verify a commit, `HEAD` by default. It copies `git archive` of that commit into the VM, so
   uncommitted changes are not included. The log is in `.cache/windows-vm/logs/`.

   ```sh
   bash scripts/cloud/windows-vm.sh verify origin/main
   ```

6. Stop the VM (its disk is kept for the next run), then stop the codespace:

   ```sh
   bash scripts/cloud/windows-vm.sh down
   ```

`windows-vm.sh shell` opens PowerShell in the VM, and `destroy` deletes its disk and keys.

## How it works

- `.devcontainer/windows-vm/devcontainer.json` is a Debian container with Docker. It does not
  replace the default Linux development container.
- `scripts/cloud/windows-vm/compose.yml` starts dockur/windows with `/dev/kvm`, 16 GB of memory,
  6 cores and a 48 GB disk (`VM_RAM`, `VM_CORES` and `VM_DISK` override them). The screen
  (8006) and SSH (2222) are bound to localhost.
- `up` generates an SSH key and a random account password in `.cache/windows-vm/`, which git
  ignores. dockur copies `oem/` into the VM and runs `install.bat` at the end of the install. It
  turns on Windows' OpenSSH server for that key, with PowerShell as its shell
  (`C:\OEM\enable-ssh.log` in the VM).
- `provision.ps1` and `verify.ps1` run in the VM over SSH. Each archived commit builds in `C:\vfs\target\<commit SHA>` with four
  jobs and incremental compilation disabled. To reclaim disk after verification, remove that
  commit's target directory inside the VM.
- No GitHub credential enters the VM: the source arrives as a tar archive over SSH.
