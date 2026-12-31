#Requires -Version 5.1
<#
.SYNOPSIS
Build the Windows x64 MSI installer for the native desktop app.

.DESCRIPTION
Requires Rust 1.100+ with the MSVC toolchain and WiX Toolset v5:
  dotnet tool install --global wix --version 5.0.2
  wix extension add --global WixToolset.UI.wixext/5.0.2

Output: desktop\dist\otaku-dashboard-<version>-x86_64.msi
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$DesktopDir = Split-Path -Parent $PSScriptRoot
Push-Location $DesktopDir
try {
    $CargoToml = Get-Content -Raw -LiteralPath (Join-Path $DesktopDir 'Cargo.toml')
    $VersionMatch = [regex]::Match($CargoToml, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $VersionMatch.Success) {
        throw 'Could not read version from Cargo.toml'
    }
    $Version = $VersionMatch.Groups[1].Value
    $MsiVersion = ($Version -split '-')[0]
    if ($MsiVersion -notmatch '^\d+\.\d+\.\d+(\.\d+)?$') {
        throw "MSI Package Version must be numeric (got '$MsiVersion' from Cargo.toml version '$Version')"
    }

    if ($env:CARGO_TARGET_DIR) {
        $TargetDir = if ([System.IO.Path]::IsPathRooted($env:CARGO_TARGET_DIR)) {
            $env:CARGO_TARGET_DIR
        } else {
            Join-Path $DesktopDir $env:CARGO_TARGET_DIR
        }
    } else {
        $TargetDir = Join-Path $DesktopDir 'target'
    }
    $Binary = if ($env:OTAKU_BINARY) {
        $env:OTAKU_BINARY
    } else {
        Join-Path $TargetDir 'release\otaku-dashboard.exe'
    }

    if (-not $SkipBuild) {
        Write-Host 'Building release binary (locked dependencies)...'
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
        }
    }
    if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
        throw "Release binary not found: $Binary (run without -SkipBuild or set OTAKU_BINARY)"
    }

    $WixCommand = Get-Command wix -ErrorAction SilentlyContinue
    if ($WixCommand) {
        $Wix = $WixCommand.Source
    } else {
        $FallbackWix = Join-Path $env:USERPROFILE '.dotnet\tools\wix.exe'
        if (Test-Path -LiteralPath $FallbackWix) {
            $Wix = $FallbackWix
        } else {
            throw 'WiX Toolset v5 not found. Install with: dotnet tool install --global wix --version 5.0.2; wix extension add --global WixToolset.UI.wixext/5.0.2'
        }
    }

    $OutputDir = Join-Path $DesktopDir 'dist'
    New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
    $Output = Join-Path $OutputDir "otaku-dashboard-$Version-x86_64.msi"
    $Wxs = Join-Path $DesktopDir 'packaging\windows\otaku-dashboard.wxs'

    $RepoLicense = [System.IO.Path]::GetFullPath((Join-Path $DesktopDir '..\LICENSE'))
    if (-not (Test-Path -LiteralPath $RepoLicense -PathType Leaf)) {
        throw "AGPL license not found: $RepoLicense"
    }

    $WixArgs = @(
        'build',
        '-arch', 'x64',
        '-ext', 'WixToolset.UI.wixext',
        '-d', "Version=$MsiVersion",
        '-d', "BinaryPath=$Binary",
        '-d', "EnvExamplePath=$(Join-Path $DesktopDir '.env.example')",
        '-d', "IconPath=$(Join-Path $DesktopDir 'assets\icon.ico')",
        '-d', "ReadmePath=$(Join-Path $DesktopDir 'README.md')",
        '-d', "AgplLicensePath=$RepoLicense",
        '-d', "BricolageLicensePath=$(Join-Path $DesktopDir 'assets\fonts\OFL-BricolageGrotesque.txt')",
        '-d', "DmMonoLicensePath=$(Join-Path $DesktopDir 'assets\fonts\OFL-DMMono.txt')",
        '-d', "AntonLicensePath=$(Join-Path $DesktopDir 'assets\fonts\OFL-Anton.txt')",
        '-d', "BarlowLicensePath=$(Join-Path $DesktopDir 'assets\fonts\OFL-Barlow.txt')",
        '-d', "BarlowCondensedLicensePath=$(Join-Path $DesktopDir 'assets\fonts\OFL-BarlowCondensed.txt')",
        '-d', "LicensePath=$(Join-Path $DesktopDir 'packaging\windows\license.rtf')",
        '-o', $Output,
        $Wxs
    )
    & $Wix @WixArgs
    if ($LASTEXITCODE -ne 0) {
        throw "wix build failed with exit code $LASTEXITCODE. Ensure WixToolset.UI.wixext is installed: wix extension add --global WixToolset.UI.wixext/5.0.2"
    }

    Write-Host "Built $Output"
    Write-Host "Version: $Version"
    Get-FileHash -Algorithm SHA256 -LiteralPath $Output | Format-List
} finally {
    Pop-Location
}
