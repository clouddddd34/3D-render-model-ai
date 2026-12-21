$ErrorActionPreference = 'Stop'
$engineDir = Join-Path $env:LOCALAPPDATA 'Creator3D'
$env:LIBTORCH = Join-Path $engineDir 'libtorch'
$env:Path = "$env:LIBTORCH\lib;$env:USERPROFILE\.cargo\bin;$env:Path"
if (!(Test-Path -LiteralPath "$env:LIBTORCH\lib\torch_cuda.dll")) {
    throw 'Run setup.ps1 first to download CUDA LibTorch.'
}
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install the MSVC x64 C++ toolchain in Visual Studio.' }
& (Join-Path $vs 'Common7\Tools\Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
$env:CREATOR3D_WEIGHTS = Join-Path $engineDir 'mini.safetensors'
cargo run --offline --locked --jobs 2 --manifest-path "$PSScriptRoot\Cargo.toml" -- @args
exit $LASTEXITCODE
