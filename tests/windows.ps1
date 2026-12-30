# Dados sintéticos. Nenhum cmdlet de rede real é executado.
$ErrorActionPreference='Stop'
function Get-NetIPConfiguration {
  [pscustomobject]@{
    NetAdapter=@{Status='Up'}
    InterfaceAlias='Teste'; InterfaceIndex=7
    IPv4Address=@([pscustomobject]@{IPAddress='192.0.2.4';PrefixLength=24})
    IPv4DefaultGateway=[pscustomobject]@{NextHop='192.0.2.1'}
  }
}
function Get-DnsClientCache { [pscustomobject]@{Type=1;Data='192.0.2.9';Entry='teste.local'} }
function Get-NetNeighbor {
  param($AddressFamily,$InterfaceIndex)
  if ($InterfaceIndex -ne 7 -or $AddressFamily -ne 'IPv4') {throw 'escopo incorreto'}
  [pscustomobject]@{IPAddress='192.0.2.9';LinkLayerAddress='02-00-00-00-00-09';State='Reachable'}
}
$scriptBlock=[scriptblock]::Create((Get-Content "$PSScriptRoot/../src/windows.ps1" -Raw))
$original=$env:SENTINEL_INDEX
try {
  $env:SENTINEL_INDEX=$null
  $net=& $scriptBlock | ConvertFrom-Json
  if ($net.gateway -ne '192.0.2.1' -or $net.prefix -ne 24){throw 'interface inválida'}
  function Get-NetIPConfiguration {
    [pscustomobject]@{NetAdapter=@{Status="Up"}; InterfaceAlias="Sem rota"; InterfaceIndex=8; IPv4Address=@([pscustomobject]@{IPAddress="192.0.2.8";PrefixLength=24}); IPv4DefaultGateway=$null}
  }
  $local=& $scriptBlock | ConvertFrom-Json
  if ($null -ne $local.gateway){throw "gateway deveria ser nulo"}
  $env:SENTINEL_INDEX='7'
  $row=& $scriptBlock | ConvertFrom-Json
  if ($row.hostname -ne 'teste.local' -or $row.state -ne 'Reachable'){throw 'vizinho inválido'}
  'OK'
} finally { $env:SENTINEL_INDEX=$original }

