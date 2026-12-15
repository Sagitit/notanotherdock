# Build the standalone preview with the same opt-in controls as the release.
$ErrorActionPreference = 'Stop'
$previous = $env:HARBOR_DIAGNOSTICS_ENDPOINT
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $workflow = Get-Content -Raw -LiteralPath '.github/workflows/windows-build.yml'
    if ($workflow -notmatch '(?m)^\s*HARBOR_DIAGNOSTICS_ENDPOINT:\s*(https://[a-zA-Z0-9.-]+/v1/reports)\s*$') {
        throw 'Missing standalone diagnostics address in the release workflow.'
    }
    $env:HARBOR_DIAGNOSTICS_ENDPOINT = $Matches[1]
    $result = cargo test --locked hidden_behaviour_tabs -- --ignored --nocapture
    $result
    if ($LASTEXITCODE -ne 0 -or $result -notcontains 'Diagnostics setting: Send diagnostics automatically') {
        throw 'The preview must offer automatic diagnostics in Settings.'
    }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Preview build failed.' }
    $folder = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $exe = Get-Item -LiteralPath (Join-Path $folder 'release/not-another-dock.exe')
    $binary = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe.FullName))
    if (!$binary.Contains($env:HARBOR_DIAGNOSTICS_ENDPOINT)) {
        throw 'Standalone diagnostics address missing from the preview executable.'
    }
    Get-FileHash -LiteralPath $exe.FullName
} finally {
    $env:HARBOR_DIAGNOSTICS_ENDPOINT = $previous
    Pop-Location
}
