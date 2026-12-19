# 설치된 mdir-next를 실행하고, 종료한 뒤 보고 있던 폴더로 이동합니다.
# PowerShell 프로필에 넣으려면:
#   . "$env:LOCALAPPDATA\Programs\mdir-next\mdir.ps1"

function mdir {
    $exe = Join-Path $PSScriptRoot "mdir-next.exe"
    & $exe @args
    $marker = Join-Path $env:TEMP "mdir-next-lastdir.txt"
    if (Test-Path -LiteralPath $marker) {
        $dest = (Get-Content -Raw -Encoding utf8 $marker).Trim()
        if ($dest -and (Test-Path -LiteralPath $dest)) {
            Set-Location -LiteralPath $dest
        }
    }
}
