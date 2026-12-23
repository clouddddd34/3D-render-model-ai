param([switch]$Gnu)
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
if ($Gnu) {
    $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
    $env:Path = "C:\msys64\ucrt64\bin;$env:Path"
    if (!(Get-Command gcc.exe -ErrorAction SilentlyContinue)) { throw 'Install MinGW-w64 GCC or add it to PATH.' }
    return
}
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
if (!(Test-Path -LiteralPath $vswhere)) { throw 'Install Visual Studio C++ Build Tools or use -Gnu.' }
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install the MSVC x64 C++ toolchain in Visual Studio.' }
& (Join-Path $vs 'Common7\Tools\Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
