# 构建 SpeakerToMic 单文件 exe（无控制台窗口）。
# 在仓库根目录运行： powershell -ExecutionPolicy Bypass -File scripts/build_exe.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release 失败" }
    New-Item -ItemType Directory -Force -Path (Join-Path $root "dist") | Out-Null
    Copy-Item -Force `
        (Join-Path $root "target\release\speaker-to-mic.exe") `
        (Join-Path $root "dist\SpeakerToMic.exe")
    Write-Host "Done -> dist\SpeakerToMic.exe"
}
finally {
    Pop-Location
}
