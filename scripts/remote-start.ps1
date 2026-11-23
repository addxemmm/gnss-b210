param([string]$RemoteHost = "gnss-b210")
ssh $RemoteHost "cd ~/workspace/gnss/app && ./scripts/gnssctl.sh start"
