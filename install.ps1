# AgentNeo Windows self-bootstrapping installer
# Usage: irm https://raw.githubusercontent.com/bkoustoov-oss/AgentNeo/main/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Repo = "bkoustoov-oss/AgentNeo"
$InstallDir = if ($env:AGENTNEO_INSTALL_DIR) { $env:AGENTNEO_INSTALL_DIR } else { Join-Path $HOME ".agentneo" }
$BinDir = Join-Path $InstallDir "bin"
$SrcDir = Join-Path $InstallDir "src"
$ExePath = Join-Path $BinDir "agentneo.exe"

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
Write-Host "[AgentNeo] Installing to $InstallDir ..." -ForegroundColor Cyan

function Refresh-SessionPath {
    $env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User")
    $CargoBin = Join-Path $HOME ".cargo\bin"
    if ((Test-Path $CargoBin) -and ($env:Path -notlike "*$CargoBin*")) {
        $env:Path = "$CargoBin;$env:Path"
    }
}

function Ensure-WindowsPrerequisites {
    $HasWinget = [bool](Get-Command winget -ErrorAction SilentlyContinue)

    if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
        Write-Host "[AgentNeo] Git not found. Installing Git..." -ForegroundColor Yellow
        if ($HasWinget) {
            winget install --id Git.Git -e --source winget --accept-package-agreements --accept-source-agreements
            Refresh-SessionPath
        } else {
            throw "Git is missing and winget is unavailable. Install Git from https://git-scm.com/download/win"
        }
    }

    # Check MSVC linker / C++ Build Tools (required by rustc on Windows)
    $HasCl = [bool](Get-Command cl.exe -ErrorAction SilentlyContinue)
    $VsWhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $HasVsBuildTools = $HasCl -or ((Test-Path $VsWhere) -and (& $VsWhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath))
    if (-not $HasVsBuildTools) {
        Write-Host "[AgentNeo] Visual C++ Build Tools not detected. Installing via winget..." -ForegroundColor Yellow
        if ($HasWinget) {
            winget install --id Microsoft.VisualStudio.2022.BuildTools -e --source winget --override "--quiet --wait --norestart --nocache --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended" --accept-package-agreements --accept-source-agreements
            Refresh-SessionPath
        }
    }

    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Host "[AgentNeo] Rust/Cargo not found. Installing rustup..." -ForegroundColor Yellow
        if ($HasWinget) {
            winget install --id Rustlang.Rustup -e --source winget --accept-package-agreements --accept-source-agreements
            Refresh-SessionPath
        }
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            $RustupInit = Join-Path $InstallDir "rustup-init.exe"
            Invoke-WebRequest -Uri "https://win.rustup.rs/x86_64" -OutFile $RustupInit -UseBasicParsing
            & $RustupInit -y --profile minimal --default-toolchain stable
            Remove-Item $RustupInit -Force -ErrorAction SilentlyContinue
            Refresh-SessionPath
        }
    }

    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "Rust/Cargo installation finished, please open a new PowerShell window and re-run."
    }
}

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
    Write-Host "[AgentNeo] Prebuilt binary not found; bootstrapping prerequisites and building from source..." -ForegroundColor Yellow
    Ensure-WindowsPrerequisites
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

& $ExePath --version
Write-Host "[AgentNeo] Installed! Launching AgentNeo GUI on http://127.0.0.1:8420 ..." -ForegroundColor Green
& $ExePath gui --port 8420 --open
