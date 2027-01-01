# Builds the signing tool and runs it in a window of its own, where the passphrase is typed.
# Usage: .\packaging\signing\run.ps1 <action> <file>
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Arguments)
$ErrorActionPreference = 'Stop'
foreach ($argument in $Arguments) {
    if ($argument -match '"' -or $argument.EndsWith('\')) { throw "Unsupported argument: $argument" }
}
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
$oldPause = $env:DOCK_SIGN_PAUSE
try {
    $llvm = Join-Path (rustc --print sysroot) 'lib\rustlib\x86_64-pc-windows-gnu\bin\llvm-dlltool.exe'
    if ((Test-Path -LiteralPath $llvm) -and ((rustc -vV) -match 'host: x86_64-pc-windows-gnu')) {
        # Encoded, so a toolchain path with a space stays one flag.
        $env:CARGO_ENCODED_RUSTFLAGS = '-C' + [char]0x1f + "dlltool=$llvm"
    }
    cargo build --locked --offline --release --manifest-path $manifest
    if ($LASTEXITCODE) { throw 'Cannot build the signing tool' }
    $metadata = cargo metadata --no-deps --locked --offline --format-version 1 --manifest-path $manifest | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot find the signing tool' }
    $tool = Join-Path $metadata.target_directory 'release\dock-sign.exe'
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    # The tool waits for Enter in its window when there is something to read.
    $env:DOCK_SIGN_PAUSE = '1'
    Write-Host 'A window opens for the signing passphrase. Waiting for it to close.'
    $quoted = $Arguments | ForEach-Object { '"' + $_ + '"' }
    $run = Start-Process -FilePath $tool -ArgumentList $quoted -WorkingDirectory (Get-Location).Path -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw 'The signing tool did not finish' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    $env:DOCK_SIGN_PAUSE = $oldPause
}
