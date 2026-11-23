param([string]$RemoteHost = "gnss-b210")
ssh $RemoteHost "cd ~/gnss-b210/app && ./scripts/gnssctl.sh start"
