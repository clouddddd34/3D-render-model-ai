param([switch]$Gnu)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\toolchain.ps1" -Gnu:$Gnu
cargo run --locked --manifest-path "$PSScriptRoot\geometry\Cargo.toml" --bin skeuos -- @args
exit $LASTEXITCODE
