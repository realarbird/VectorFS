#!/usr/bin/env bash
# Runs VectorFS's Windows verify and GPU smoke in a Windows 11 VM (dockur/windows) on a Linux host
# with KVM, such as a GitHub codespace opened with .devcontainer/windows-vm.
# See docs/cloud/windows-vm.md.
#
#   windows-vm.sh check          is KVM and Docker available here?
#   windows-vm.sh up             start the VM (installs Windows on first start) and wait for SSH
#   windows-vm.sh provision      install the MSVC build tools and Rust 1.99.1 in the VM
#   windows-vm.sh verify [REV]   copy REV (default HEAD) into the VM, run verify and the smoke
#   windows-vm.sh shell          open PowerShell in the VM over SSH
#   windows-vm.sh down           stop the VM, keeping its disk
#   windows-vm.sh destroy        stop the VM and delete its disk and keys
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
here="$root/scripts/cloud/windows-vm"
state="${VM_STATE:-$root/.cache/windows-vm}"
key="$state/id_ed25519"
port=2222
# A first start downloads and installs Windows; allow up to this long for SSH to answer.
wait_minutes="${VM_WAIT_MINUTES:-90}"

ssh_options=(-i "$key" -o StrictHostKeyChecking=accept-new -o "UserKnownHostsFile=$state/known_hosts"
    -o ConnectTimeout=10 -o ServerAliveInterval=30 -o BatchMode=yes)

vm() { ssh "${ssh_options[@]}" -p "$port" vectorfs@127.0.0.1 "$@"; }
copy() { scp "${ssh_options[@]}" -P "$port" "$@"; }
compose() {
    VM_STATE="$state" VM_PASSWORD="$(cat "$state/password" 2>/dev/null || echo unset)" \
        docker compose -f "$here/compose.yml" "$@"
}

check() {
    if [[ ! -e /dev/kvm ]]; then
        echo "No /dev/kvm: this machine cannot run the Windows VM at a usable speed." >&2
        echo "In a codespace, its host does not offer nested virtualization; delete it." >&2
        return 1
    fi
    if [[ ! -r /dev/kvm || ! -w /dev/kvm ]]; then
        echo "/dev/kvm exists but $(id -un) cannot use it: $(ls -l /dev/kvm)" >&2
        return 1
    fi
    if ! docker info >/dev/null 2>&1; then
        echo "Docker is not running (the windows-vm dev container provides it)." >&2
        return 1
    fi
    echo "Ready: $(ls -l /dev/kvm); Docker $(docker version --format '{{.Server.Version}}')"
}

up() {
    check
    mkdir -p "$state/oem" "$state/storage" "$state/logs"
    [[ -f "$key" ]] || ssh-keygen -q -t ed25519 -N '' -f "$key" -C vectorfs-windows-vm
    if [[ ! -f "$state/password" ]]; then
        (umask 077 && head -c 18 /dev/urandom | base64 | tr -d '/+=' > "$state/password")
    fi
    cp "$here/oem/install.bat" "$here/oem/enable-ssh.ps1" "$state/oem/"
    cp "$key.pub" "$state/oem/authorized_keys"
    compose up -d
    echo "Waiting up to $wait_minutes minutes for SSH. Watch the screen on forwarded port 8006."
    local deadline=$((SECONDS + wait_minutes * 60))
    until vm 'exit 0' 2>/dev/null; do
        if ((SECONDS > deadline)); then
            echo "SSH did not answer. Check port 8006, and C:\\OEM\\enable-ssh.log in the VM." >&2
            return 1
        fi
        sleep 30
    done
    echo "The VM answers on SSH."
}

provision() {
    vm 'New-Item -ItemType Directory -Force C:\vfs | Out-Null'
    copy "$here/provision.ps1" "$here/verify.ps1" vectorfs@127.0.0.1:C:/vfs/
    vm 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\vfs\provision.ps1'
}

verify() {
    local sha log status
    sha="$(git -C "$root" rev-parse --verify "${1:-HEAD}^{commit}")"
    mkdir -p "$state/logs"
    git -C "$root" archive --format=tar -o "$state/src-$sha.tar" "$sha"
    copy "$here/verify.ps1" "$state/src-$sha.tar" vectorfs@127.0.0.1:C:/vfs/
    rm -f "$state/src-$sha.tar"
    vm "Remove-Item -Recurse -Force C:\\vfs\\src\\$sha -ErrorAction SilentlyContinue;
        New-Item -ItemType Directory -Force C:\\vfs\\src\\$sha | Out-Null;
        tar -xf C:\\vfs\\src-$sha.tar -C C:\\vfs\\src\\$sha; Remove-Item C:\\vfs\\src-$sha.tar"
    log="$state/logs/verify-${sha:0:12}-$(date -u +%Y%m%dT%H%M%SZ).log"
    echo "Windows verify of $sha; log: $log"
    set +e
    vm "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\vfs\\verify.ps1 -Source C:\\vfs\\src\\$sha" 2>&1 |
        tee "$log"
    status=${PIPESTATUS[0]}
    set -e
    echo "exit=$status" | tee -a "$log"
    return "$status"
}

case "${1:-}" in
    check) check ;;
    up) up ;;
    provision) provision ;;
    verify) verify "${2:-HEAD}" ;;
    shell) vm ;;
    down) compose down ;;
    destroy) compose down && rm -rf "$state" ;;
    *) sed -n '2,15p' "$0" >&2; exit 2 ;;
esac
