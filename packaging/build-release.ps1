# 일반 사용자용 릴리즈 실행 파일과 설치 프로그램을 만듭니다.
# Rust와 Visual Studio는 이 스크립트를 돌리는 개발 PC에만 있으면 됩니다.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release
if ($LASTEXITCODE -ne 0) {
    throw "릴리즈 빌드에 실패했습니다."
}

$exe = Join-Path $root "target\release\mdir-next.exe"
if (-not (Test-Path -LiteralPath $exe)) {
    throw "릴리즈 실행 파일이 없습니다: $exe"
}

$dist = Join-Path $root "dist"
$stage = Join-Path $dist "mdir-next-0.1.0-windows-x64"
New-Item -ItemType Directory -Force -Path $dist | Out-Null
if (Test-Path -LiteralPath $stage) {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item -LiteralPath $exe -Destination (Join-Path $stage "mdir-next.exe")
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "mdir.cmd") -Destination $stage
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "mdir.ps1") -Destination $stage
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "config.toml") -Destination $stage
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "읽어보기.txt") -Destination $stage

$zip = Join-Path $dist "mdir-next-0.1.0-windows-x64.zip"
if (Test-Path -LiteralPath $zip) {
    Remove-Item -LiteralPath $zip -Force
}
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip

$iscc = Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"
if (-not (Test-Path -LiteralPath $iscc)) {
    $iscc = Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"
}
if (-not (Test-Path -LiteralPath $iscc)) {
    throw "Inno Setup 6 컴파일러를 찾지 못했습니다. winget install JRSoftware.InnoSetup"
}

& $iscc (Join-Path $PSScriptRoot "mdir-next.iss")
if ($LASTEXITCODE -ne 0) {
    throw "설치 프로그램 만들기에 실패했습니다."
}

$setup = Join-Path $dist "mdir-next-0.1.0-setup.exe"
$setupZip = Join-Path $dist "mdir-next-0.1.0-setup.zip"
if (Test-Path -LiteralPath $setupZip) {
    Remove-Item -LiteralPath $setupZip -Force
}
Compress-Archive -Path $setup -DestinationPath $setupZip

$download = Join-Path $root "landing\download"
New-Item -ItemType Directory -Force -Path $download | Out-Null
Get-ChildItem -LiteralPath $download -Filter "*.exe" -ErrorAction SilentlyContinue | Remove-Item -Force
Copy-Item -LiteralPath $setupZip -Destination (Join-Path $download "mdir-next-0.1.0-setup.zip") -Force
Copy-Item -LiteralPath $zip -Destination (Join-Path $download "mdir-next-0.1.0-windows-x64.zip") -Force

Write-Output "release exe : $exe"
Write-Output "setup       : $setup"
Write-Output "setup zip   : $setupZip"
Write-Output "zip         : $zip"
