param([switch]$ImageEditor)
$ErrorActionPreference = 'Stop'
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
foreach ($component in 'geometry', 'src-tauri') {
    cargo fetch --locked --manifest-path "$PSScriptRoot\$component\Cargo.toml"
    if ($LASTEXITCODE) { throw "Unable to fetch dependencies for $component" }
}
Push-Location $PSScriptRoot
try {
    npm.cmd ci
    if ($LASTEXITCODE) { throw 'Unable to install Studio dependencies' }
} finally {
    Pop-Location
}
if ($ImageEditor) {
    . "$PSScriptRoot\toolchain.ps1"
    & "$PSScriptRoot\image-editor\setup.ps1"
}
