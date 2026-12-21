param([switch]$Build)
$ErrorActionPreference = 'Stop'
$engineDir = Join-Path $env:LOCALAPPDATA 'Creator3D'
$env:LIBTORCH = Join-Path $engineDir 'libtorch'
$env:Path = "$env:LIBTORCH\lib;$env:USERPROFILE\.cargo\bin;$env:Path"
if (!(Test-Path -LiteralPath "$env:LIBTORCH\lib\torch_cuda.dll")) { throw 'Run setup.ps1 first.' }
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install the MSVC x64 C++ toolchain in Visual Studio.' }
& (Join-Path $vs 'Common7\Tools\Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
Push-Location $PSScriptRoot
try {
    cargo build --offline --locked --jobs 2 --bin creator3d
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force 'src-tauri\binaries' | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'target\debug\creator3d.exe') -Destination 'src-tauri\binaries\creator3d-x86_64-pc-windows-msvc.exe' -Force
    if ($Build) { npm.cmd run tauri -- build --ci } else { npm.cmd run tauri -- dev --no-watch }
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
