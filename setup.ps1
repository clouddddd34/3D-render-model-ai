$ErrorActionPreference = 'Stop'
$engineDir = Join-Path $env:LOCALAPPDATA 'Creator3D'
[void](New-Item -ItemType Directory -Force -Path $engineDir)

function Get-VerifiedFile([string]$Url, [string]$Name, [string]$Digest) {
    $path = Join-Path $engineDir $Name
    if (Test-Path -LiteralPath $path) {
        if ((Get-FileHash -LiteralPath $path).Hash -eq $Digest) { return }
        throw "Unexpected existing file at $path. Move it before retrying."
    }
    curl.exe --fail --location --retry 3 --output "$path.partial" $Url
    if ($LASTEXITCODE) { throw "Download failed for $Name" }
    if ((Get-FileHash -LiteralPath "$path.partial").Hash -ne $Digest) {
        throw "Checksum mismatch for $Name"
    }
    Move-Item -LiteralPath "$path.partial" -Destination $path
}

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo fetch --locked --manifest-path "$PSScriptRoot\Cargo.toml"
if ($LASTEXITCODE) { throw 'Unable to fetch Rust dependencies' }

if (!(Test-Path -LiteralPath "$engineDir\libtorch\build-version") -or
    !(Test-Path -LiteralPath "$engineDir\libtorch\lib\torch_cuda.dll")) {
    Get-VerifiedFile 'https://download.pytorch.org/libtorch/cu128/libtorch-win-shared-with-deps-2.10.0%2Bcu128.zip' 'torch.zip' '16803EEA936230646E6C48464887893C0C6F6DB4FBC2F7EC9329DA6549AD63E8'
    $staging = Join-Path $engineDir ([guid]::NewGuid().ToString())
    [void](New-Item -ItemType Directory -Path $staging)
    tar.exe -xf "$engineDir\torch.zip" -C $staging
    if ($LASTEXITCODE) { throw 'LibTorch extraction failed' }
    if (Test-Path -LiteralPath "$engineDir\libtorch") { throw 'Move the incomplete libtorch folder before retrying.' }
    Move-Item -LiteralPath "$staging\libtorch" -Destination $engineDir
    Remove-Item -LiteralPath $staging
    Remove-Item -LiteralPath "$engineDir\torch.zip"
}

Get-VerifiedFile 'https://huggingface.co/tencent/Hunyuan3D-2mini/resolve/f90a0f7df7d5e6f71109cf333f6a95a0ae3194a6/hunyuan3d-dit-v2-mini-turbo/model.fp16.safetensors' 'mini.safetensors' 'bdbcef30dd0149a281e17d5b5b1fdad1122c904e098a42f3100e04e03c247bc4'
Write-Host "Model and CUDA LibTorch available in $engineDir"
