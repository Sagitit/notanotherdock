# Preflight by default. -Sign creates and verifies a signed copy; it never changes the input.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$Thumbprint,
    [Parameter(Mandatory)][string]$SignTool,
    [ValidateSet('CurrentUser', 'LocalMachine')][string]$StoreLocation = 'CurrentUser',
    [string]$TimestampUrl,
    [string]$Output,
    [switch]$Sign
)
$ErrorActionPreference = 'Stop'
$source = (Resolve-Path -LiteralPath $Installer).Path
$tool = (Get-Command $SignTool -CommandType Application -ErrorAction Stop).Source
$cert = Get-Item -LiteralPath "Cert:\$StoreLocation\My\$Thumbprint" -ErrorAction Stop
$now = Get-Date
if (!$cert.HasPrivateKey -or $now -lt $cert.NotBefore -or $now -ge $cert.NotAfter) {
    throw 'Certificate needs an accessible private key and must be within its validity period.'
}
$usage = $cert.Extensions | Where-Object { $_ -is [Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension] }
if (!($usage.EnhancedKeyUsages | Where-Object { $_.Value -eq '1.3.6.1.5.5.7.3.3' })) {
    throw 'Certificate must have the code-signing enhanced key usage.'
}
$chain = [Security.Cryptography.X509Certificates.X509Chain]::new()
try {
    if (!$chain.Build($cert)) { throw 'Certificate chain validation failed on this device.' }
} finally { $chain.Dispose() }
$info = [Diagnostics.FileVersionInfo]::GetVersionInfo($source)
if ($info.ProductName -ne 'Not Another Dock') { throw 'Unexpected installer product.' }
Write-Host "Preflight passed for $($cert.Subject); expires $($cert.NotAfter.ToString('s'))."
if (!$Sign) { return }
if (!$Output -or !$TimestampUrl -or $TimestampUrl -notmatch '^https://[^\s]+$') {
    throw 'Signing requires an output path and HTTPS RFC 3161 timestamp URL.'
}
if (Test-Path -LiteralPath $Output) { throw 'Output already exists; refusing to overwrite.' }
$absoluteOutput = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
[IO.File]::Copy($source, $absoluteOutput)
$dest = (Resolve-Path -LiteralPath $Output).Path
$arguments = @('sign', '/fd', 'SHA256', '/sha1', $Thumbprint, '/s', 'My', '/tr', $TimestampUrl, '/td', 'SHA256')
if ($StoreLocation -eq 'LocalMachine') { $arguments += '/sm' }
& $tool @arguments $dest
if ($LASTEXITCODE) { throw "Signing failed. Discard unverified output: $dest" }
& $tool verify /pa /all /v $dest
if ($LASTEXITCODE) { throw "Signature verification failed. Discard unverified output: $dest" }
$signature = Get-AuthenticodeSignature -LiteralPath $dest
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $Thumbprint.ToUpperInvariant() -or !$signature.TimeStamperCertificate) {
    throw "Signer or timestamp verification failed. Discard unverified output: $dest"
}
Get-FileHash -LiteralPath $dest -Algorithm SHA256
