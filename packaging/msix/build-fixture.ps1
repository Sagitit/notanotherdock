# Local packaging validation only. Never submit this fixture to Partner Center.
param([Parameter(Mandatory)][string]$MakeAppx)
$ErrorActionPreference = 'Stop'
Write-Warning 'NON-SUBMITTABLE FIXTURE: identity is fictional and package is unsigned.'
& (Join-Path $PSScriptRoot 'build.ps1') `
    -IdentityName 'HarborDock.LocalValidationFixture' `
    -Publisher 'CN=Harbor Dock Local Validation Fixture' `
    -PublisherDisplayName 'Local Validation Fixture' `
    -AppDisplayName 'Harbor Dock Local Validation Fixture' `
    -MakeAppx $MakeAppx
if ($LASTEXITCODE) { throw 'Fixture build failed.' }
