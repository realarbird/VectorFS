@echo off
rem dockur/windows copies this folder to C:\OEM and runs this file once, at the end of the
rem unattended install. It turns on the OpenSSH server with the key windows-vm.sh generated.
powershell -NoProfile -ExecutionPolicy Bypass -File C:\OEM\enable-ssh.ps1 > C:\OEM\enable-ssh.log 2>&1
