# Turns on the OpenSSH server, authorizes the key in C:\OEM\authorized_keys for the administrator
# account, and makes PowerShell the shell for SSH commands. The log is C:\OEM\enable-ssh.log.
$ErrorActionPreference = 'Stop'
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
Set-Service -Name sshd -StartupType Automatic
Start-Service sshd
if (-not (Get-NetFirewallRule -Name 'sshd-vectorfs' -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -Name 'sshd-vectorfs' -DisplayName 'OpenSSH (VectorFS)' -Enabled True `
        -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22 | Out-Null
}
$keys = 'C:\ProgramData\ssh\administrators_authorized_keys'
Copy-Item 'C:\OEM\authorized_keys' $keys -Force
icacls.exe $keys /inheritance:r /grant 'Administrators:F' /grant 'SYSTEM:F' | Out-Null
New-ItemProperty -Path 'HKLM:\SOFTWARE\OpenSSH' -Name DefaultShell -PropertyType String -Force `
    -Value 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' | Out-Null
Restart-Service sshd
