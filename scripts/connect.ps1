param(
  [string]$RemoteHost = "gnss-b210",
  [int]$LocalPort = 8080
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$logDir = Join-Path $root "logs"
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$pidFile = Join-Path $logDir "tunnel.pid"

if (Test-Path $pidFile) {
  $old = Get-Content $pidFile -ErrorAction SilentlyContinue
  if ($old -and (Get-Process -Id $old -ErrorAction SilentlyContinue)) {
    Write-Host "tunnel already running, pid $old"
    Start-Process "http://127.0.0.1:$LocalPort"
    exit 0
  }
}

$args = @(
  "-N",
  "-o", "ExitOnForwardFailure=yes",
  "-o", "ServerAliveInterval=30",
  "-L", "$LocalPort`:127.0.0.1:8080",
  $RemoteHost
)
$p = Start-Process -FilePath "ssh" -ArgumentList $args -PassThru -WindowStyle Hidden
$p.Id | Set-Content -Path $pidFile -Encoding ascii
Start-Sleep -Seconds 1
Write-Host "tunnel pid $($p.Id): http://127.0.0.1:$LocalPort"
Start-Process "http://127.0.0.1:$LocalPort"
