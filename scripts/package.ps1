param(
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][string]$Destination,
    [switch]$RequireSignature
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$manifest = Get-Content "$root/Cargo.toml" -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') { throw 'Missing package version' }
$version = $Matches[1]
if ($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -cne "v$version") { throw 'Tag/version mismatch' }
$exe = Get-Item -LiteralPath $Executable
$info = $exe.VersionInfo
if ($exe.Name -cne 'apex-sentinel.exe' -or $info.ProductName -cne 'Apex Sentinel' -or
    $info.CompanyName -cne 'Apex IT' -or $info.OriginalFilename -cne $exe.Name -or
    $info.FileVersion -cne $version -or $info.ProductVersion -cne $version) { throw 'Unexpected Windows metadata' }
Add-Type -AssemblyName System.Drawing
$icon = [System.Drawing.Icon]::ExtractAssociatedIcon($exe.FullName)
if (!$icon) { throw 'Missing icon' }
$icon.Dispose()
$signature = Get-AuthenticodeSignature -LiteralPath $exe.FullName
if ($RequireSignature) {
    if ($env:SIGNPATH_CERT_SHA256 -notmatch '^[a-fA-F0-9]{64}$' -or
        $signature.Status -ne 'Valid' -or !$signature.TimeStamperCertificate -or
        $signature.SignerCertificate.GetCertHashString('SHA256') -ne $env:SIGNPATH_CERT_SHA256) {
        throw 'Invalid signature, certificate or timestamp'
    }
} elseif ($signature.Status -ne 'NotSigned') { throw 'Expected unsigned input' }
$dir = New-Item -ItemType Directory -Path $Destination -ErrorAction Stop
$file = Join-Path $dir.FullName $exe.Name
Copy-Item -LiteralPath $exe.FullName -Destination $file
$hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  apex-sentinel.exe" | Set-Content "$file.sha256" -Encoding ascii
Write-Output "Apex Sentinel $version | $($signature.Status) | $hash"
