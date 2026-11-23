param(
  [string]$HostName = "192.168.100.247",
  [int]$Port = 8080
)

$url = "http://${HostName}:${Port}"
Write-Host "opening $url"
Start-Process $url
