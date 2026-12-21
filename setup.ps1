param([switch]$ImageEditor)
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
if ($ImageEditor) {
    $base = 'https://huggingface.co/timbrooks/instruct-pix2pix/resolve/31519b5cb02a7fd89b906d88731cd4d6a7bbf88d'
    New-Item -ItemType Directory -Force (Join-Path $engineDir 'editor') | Out-Null
    Get-VerifiedFile "$base/unet/diffusion_pytorch_model.fp16.safetensors" 'editor/unet.safetensors' '0d6bbc0a95dd125196d327a660b43d24c56f433eb30d2776f1327fb86bd38f78'
    Get-VerifiedFile "$base/vae/diffusion_pytorch_model.fp16.safetensors" 'editor/vae.safetensors' '4fbcf0ebe55a0984f5a5e00d8c4521d52359af7229bb4d81890039d2aa16dd7c'
    Get-VerifiedFile "$base/text_encoder/model.fp16.safetensors" 'editor/clip.safetensors' '77795e2023adcf39bc29a884661950380bd093cf0750a966d473d1718dc9ef4e'
    Get-VerifiedFile "$base/tokenizer/vocab.json" 'editor/vocab.json' 'e089ad92ba36837a0d31433e555c8f45fe601ab5c221d4f607ded32d9f7a4349'
    Get-VerifiedFile "$base/tokenizer/merges.txt" 'editor/merges.txt' '9fd691f7c8039210e0fced15865466c65820d09b63988b0174bfe25de299051a'
}
Write-Host "Model and CUDA LibTorch available in $engineDir"
