param(
    [switch]$SkipLinux,
    [switch]$GiftEdition
)

$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir

try {
    $CargoTargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RootDir "target" }
    $DistDir = Join-Path $RootDir "dist"
    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

    $Prefix = if ($GiftEdition) { "lelesketch-gift" } else { "lelesketch" }

    Write-Host "==> Building Windows release ($Prefix)..." -ForegroundColor Cyan
    if ($GiftEdition) {
        cargo build --release -p lelesketch --features gift-edition
    } else {
        cargo build --release -p lelesketch
    }
    if ($LASTEXITCODE -ne 0) { throw "Windows release build failed." }

    $WinExeSrc = Join-Path $CargoTargetDir "release\lelesketch.exe"
    if (-not (Test-Path $WinExeSrc)) {
        throw "Expected binary not found at $WinExeSrc"
    }

    $WinExeDist = Join-Path $DistDir "$Prefix-windows-x86_64.exe"
    try {
        Copy-Item $WinExeSrc $WinExeDist -Force
    } catch {
        Write-Warning "Could not overwrite locked $WinExeDist (close the running app to update the standalone exe)."
    }

    # Portable ZIP (with lelesketch.exe inside)
    $WinZipStage = Join-Path $DistDir "_win_stage"
    New-Item -ItemType Directory -Force -Path $WinZipStage | Out-Null
    Copy-Item $WinExeSrc (Join-Path $WinZipStage "lelesketch.exe") -Force
    $WinZipDist = Join-Path $DistDir "$Prefix-windows-x86_64.zip"
    Compress-Archive -Path (Join-Path $WinZipStage "lelesketch.exe") -DestinationPath $WinZipDist -Force
    Remove-Item -Recurse -Force $WinZipStage

    # Bundled Windows Setup (.exe)
    Write-Host "==> Packaging bundled Windows installer (.exe)..." -ForegroundColor Cyan
    $PayloadDir = Join-Path $RootDir "crates\lelesketch-setup\payload"
    New-Item -ItemType Directory -Force -Path $PayloadDir | Out-Null
    $PayloadGz = Join-Path $PayloadDir "lelesketch.exe.gz"

    $InStream = [System.IO.File]::OpenRead($WinExeSrc)
    try {
        $OutStream = [System.IO.File]::Create($PayloadGz)
        try {
            $GzStream = New-Object System.IO.Compression.GzipStream($OutStream, [System.IO.Compression.CompressionLevel]::Optimal)
            try {
                $InStream.CopyTo($GzStream)
            } finally {
                $GzStream.Dispose()
            }
        } finally {
            $OutStream.Dispose()
        }
    } finally {
        $InStream.Dispose()
    }

    try {
        cargo build --release -p lelesketch-setup --features bundled
        if ($LASTEXITCODE -ne 0) { throw "Windows setup build failed." }
    } finally {
        if (Test-Path $PayloadGz) { Remove-Item -Force $PayloadGz }
    }

    $SetupExeSrc = Join-Path $CargoTargetDir "release\lelesketch-setup.exe"
    $SetupExeDist = Join-Path $DistDir "$Prefix-windows-x86_64-setup.exe"
    Copy-Item $SetupExeSrc $SetupExeDist -Force

    # Cross-compile Linux release via cargo-zigbuild
    if (-not $SkipLinux -and -not $GiftEdition) {
        if (-not (Get-Command cargo-zigbuild -ErrorAction SilentlyContinue)) {
            Write-Warning "cargo-zigbuild not found; skipping Linux release build."
        } else {
            Write-Host "==> Cross-compiling Linux x86_64 release via cargo-zigbuild (glibc 2.28)..." -ForegroundColor Cyan
            cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.28 -p lelesketch
            if ($LASTEXITCODE -ne 0) { throw "Linux zigbuild failed." }

            $LinuxBinSrc = Join-Path $CargoTargetDir "x86_64-unknown-linux-gnu\release\lelesketch"
            if (-not (Test-Path $LinuxBinSrc)) {
                throw "Expected Linux binary not found at $LinuxBinSrc"
            }

            $LinuxStageRoot = Join-Path $DistDir "_linux_stage"
            $LinuxPkgDir = Join-Path $LinuxStageRoot "lelesketch-linux-x86_64"
            New-Item -ItemType Directory -Force -Path $LinuxPkgDir | Out-Null

            Copy-Item $LinuxBinSrc (Join-Path $LinuxPkgDir "lelesketch") -Force
            Copy-Item (Join-Path $RootDir "crates\lelesketch-app\assets\icon.png") (Join-Path $LinuxPkgDir "icon.png") -Force

            # Ensure LF line endings on install.sh
            $InstallShSrc = Join-Path $RootDir "packaging\linux\install.sh"
            $InstallShText = (Get-Content -Raw $InstallShSrc) -replace "`r`n", "`n"
            [System.IO.File]::WriteAllText((Join-Path $LinuxPkgDir "install.sh"), $InstallShText, (New-Object System.Text.UTF8Encoding $false))
            [System.IO.File]::WriteAllText((Join-Path $DistDir "install.sh"), $InstallShText, (New-Object System.Text.UTF8Encoding $false))

            $LinuxTarGz = Join-Path $DistDir "lelesketch-linux-x86_64.tar.gz"
            tar.exe -czf $LinuxTarGz -C $LinuxStageRoot "lelesketch-linux-x86_64"
            if ($LASTEXITCODE -ne 0) { throw "Failed creating Linux tar.gz archive." }

            $LinuxZip = Join-Path $DistDir "lelesketch-linux-x86_64.zip"
            Compress-Archive -Path (Join-Path $LinuxPkgDir "lelesketch") -DestinationPath $LinuxZip -Force

            Remove-Item -Recurse -Force $LinuxStageRoot
        }
    }

    Write-Host "`n==> Release artifacts in ${DistDir}:" -ForegroundColor Green
    Get-ChildItem $DistDir | Select-Object Name, Length | Format-Table -AutoSize
}
finally {
    Pop-Location
}
