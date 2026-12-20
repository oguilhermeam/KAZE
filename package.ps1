param(
    [string]$Repository = "",
    [string]$Compiler = ""
)
$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
$previous = $env:KAZE_REPOSITORY
try {
    if ($Repository) {
        if ($Repository -notmatch '^[a-zA-Z0-9][a-zA-Z0-9-]*/[a-zA-Z0-9_][a-zA-Z0-9._-]*$') {
            throw "Expected the public GitHub repository in owner/repository format."
        }
        $env:KAZE_REPOSITORY = $Repository
    } else {
        Remove-Item Env:KAZE_REPOSITORY -ErrorAction SilentlyContinue
    }
    if (!$Compiler) {
        $Compiler = @(
            "target\inno\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
        ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    }
    if (!$Compiler) { throw "Install Inno Setup 6.7.4 or pass -Compiler with the path to ISCC.exe." }
    cargo build --locked --release
    if ($LASTEXITCODE) { throw "Rust build failed." }
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item -LiteralPath target\release\kaze.exe -Destination dist\KAZE.exe
    & $Compiler /Q installer\KAZE.iss
    if ($LASTEXITCODE) { throw "Setup compilation failed." }
    Get-FileHash dist\KAZE.exe,dist\KAZE-Setup.exe -Algorithm SHA256 |
        ForEach-Object { "$($_.Hash.ToLowerInvariant())  $(Split-Path $_.Path -Leaf)" } |
        Set-Content dist\SHA256SUMS.txt -Encoding ascii
} finally {
    $env:KAZE_REPOSITORY = $previous
    Pop-Location
}
