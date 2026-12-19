# mdir-next를 실행하고, 종료한 뒤 보고 있던 폴더로 이동합니다.
# 이 창의 위치를 바꾸려면 점 소스로 불러옵니다.
#   . .\scripts\mdir.ps1
#   mdir

function mdir {
    $root = Split-Path -Parent $PSScriptRoot
    $release = Join-Path $root "target\release\mdir-next.exe"
    $debug = Join-Path $root "target\debug\mdir-next.exe"
    if (Test-Path -LiteralPath $release) {
        $exe = $release
    } else {
        $exe = $debug
    }
    & $exe @args
    $marker = Join-Path $env:TEMP "mdir-next-lastdir.txt"
    if (Test-Path -LiteralPath $marker) {
        $dest = (Get-Content -Raw -Encoding utf8 $marker).Trim()
        if ($dest -and (Test-Path -LiteralPath $dest)) {
            Set-Location -LiteralPath $dest
        }
    }
}
