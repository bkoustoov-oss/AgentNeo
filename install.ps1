# AgentNeo Windows installer
# Usage: irm https://raw.githubusercontent.com/Koustoov/AgentNeo/main/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Repo = "bkoustoov-oss/AgentNeo"
$InstallDir = if ($env:AGENTNEO_INSTALL_DIR) { $env:AGENTNEO_INSTALL_DIR } else { Join-Path $HOME ".agentneo" }
$BinDir = Join-Path $InstallDir "bin"
$SrcDir = Join-Path $InstallDir "src"
$ExePath = Join-Path $BinDir "agentneo.exe"

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
Write-Host "[AgentNeo] Installing to $InstallDir ..." -ForegroundColor Cyan

$ZipUrl = "https://github.com/$Repo/releases/latest/download/agentneo-x86_64-pc-windows-msvc.zip"
$ZipPath = Join-Path $InstallDir "agentneo.zip"

$Downloaded = $false
try {
    Invoke-WebRequest -Uri $ZipUrl -OutFile $ZipPath -UseBasicParsing -ErrorAction Stop
    Expand-Archive -Path $ZipPath -DestinationPath $BinDir -Force
    Remove-Item $ZipPath -Force
    $Downloaded = Test-Path $ExePath
} catch {
    $Downloaded = $false
}

if (-not $Downloaded) {
    Write-Host "[AgentNeo] Prebuilt binary not found; building from source..." -ForegroundColor Yellow
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "Rust/Cargo is required to build from source. Install from https://rustup.rs and re-run."
    }
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
        throw "Git is required to clone $Repo."
    }
    if (Test-Path $SrcDir) { Remove-Item -Recurse -Force $SrcDir }
    git clone --depth 1 "https://github.com/$Repo.git" $SrcDir
    Push-Location $SrcDir
    try {
        cargo build --release
        Copy-Item (Join-Path $SrcDir "target\release\agentneo.exe") $ExePath -Force
    } finally {
        Pop-Location
    }
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$BinDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$BinDir;$UserPath", "User")
    $env:Path = "$BinDir;$env:Path"
}

Write-Host "[AgentNeo] Installed! Launching AgentNeo GUI on http://127.0.0.1:8420 ..." -ForegroundColor Green
& $ExePath gui --port 8420 --open
