param([switch]$Build, [switch]$Gnu)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\toolchain.ps1" -Gnu:$Gnu
Push-Location $PSScriptRoot
try {
    $triple = $env:RUSTUP_TOOLCHAIN.Substring('stable-'.Length)
    cargo build --locked --release --manifest-path geometry/Cargo.toml --target-dir geometry/target --bin skeuos
    if ($LASTEXITCODE) { throw 'Skeuos build failed.' }
    New-Item -ItemType Directory -Force 'src-tauri\binaries' | Out-Null
    Copy-Item -LiteralPath 'geometry\target\release\skeuos.exe' -Destination "src-tauri\binaries\skeuos-$triple.exe" -Force
    $config = 'src-tauri/tauri.skeuos.conf.json'
    if ($Build) {
        npm.cmd run tauri -- build --ci --config $config
    } else {
        npm.cmd run tauri -- dev --no-watch --config $config
    }
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
