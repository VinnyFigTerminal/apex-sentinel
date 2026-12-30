$ErrorActionPreference='Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
if ($env:SENTINEL_INDEX) {
  $names=@{}
  Get-DnsClientCache -ErrorAction SilentlyContinue | Where-Object { $_.Type -eq 1 } | ForEach-Object { if ($_.Data) { $names[$_.Data]=$_.Entry } }
  $rows=@(Get-NetNeighbor -AddressFamily IPv4 -InterfaceIndex ([int]$env:SENTINEL_INDEX) | ForEach-Object {
    @{ip=[string]$_.IPAddress;mac=$_.LinkLayerAddress;hostname=$names[$_.IPAddress];state=[string]$_.State}
  })
} else {
  $rows=@(Get-NetIPConfiguration | Where-Object { $_.NetAdapter.Status -eq 'Up' } | ForEach-Object {
    $cfg=$_
    $gateway=$null
    if ($cfg.IPv4DefaultGateway) { $gateway=[string]($cfg.IPv4DefaultGateway | Select-Object -First 1 -ExpandProperty NextHop) }
    foreach ($addr in $cfg.IPv4Address) {
      @{id=$cfg.InterfaceIndex;name=$cfg.InterfaceAlias;ip=[string]$addr.IPAddress;prefix=$addr.PrefixLength;gateway=$gateway}
    }
  })
}
ConvertTo-Json -Compress -InputObject $rows


