# Run on the maintainer's PC after reviewing the final build.
param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference = 'Stop'
$source = (Resolve-Path -LiteralPath $Installer).Path
$root = Split-Path $PSScriptRoot
$oldFixture = $env:DOCK_SIGNED_TEST_FIXTURE
Push-Location $root
try {
    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read package version' }
    $version = ($metadata.packages | Where-Object name -eq 'not-another-dock').version
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($source)
    if ($info.ProductName -ne 'Not Another Dock' -or $info.FileVersion -ne $version -or $info.ProductVersion -ne $version) {
        throw 'Unexpected installer product or version'
    }
    $hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
    $dir = Join-Path $metadata.target_directory "signed\$version\$hash"
    $dest = Join-Path $dir 'NotAnotherDock.exe'
    if (Test-Path -LiteralPath $dir) { throw "Existing output at $dir. Refusing to overwrite it." }
    New-Item -ItemType Directory -Path $dir | Out-Null
    [IO.File]::Copy($source, $dest)
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $hash) { throw 'Installer changed during staging' }
    # The passphrase is typed in the window this opens. It shows the same file and SHA-256.
    Write-Host "Signing $dest"
    Write-Host "SHA-256: $hash"
    & (Join-Path $PSScriptRoot 'signing\run.ps1') sign $dest
    if (!(Test-Path -LiteralPath "$dest.minisig")) { throw 'Signing failed' }
    $env:DOCK_SIGNED_TEST_FIXTURE = $dest
    cargo test --locked --offline --quiet update::tests::local_minisign_release_gate -- --ignored --exact
    if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $dest).Hash -ne $hash) { throw 'Update verification failed' }
    Get-FileHash -LiteralPath $dest,"$dest.minisig" | Format-List
} finally {
    $env:DOCK_SIGNED_TEST_FIXTURE = $oldFixture
    Pop-Location
}
