<#
.SYNOPSIS
    Installs velm and the term-* companion binaries on Windows (x86_64).

.DESCRIPTION
    Downloads the latest (or specified) velm Windows x86_64 release archive from
    GitHub Releases, verifies its SHA-256 checksum, extracts the binaries into
    %LOCALAPPDATA%\velm\bin, and adds that folder to the user PATH.

.EXAMPLE
    irm https://raw.githubusercontent.com/Nokky21/velm/main/scripts/install.ps1 | iex

.EXAMPLE
    .\scripts\install.ps1 -Version v0.1.0 -InstallDir "$env:LOCALAPPDATA\velm\bin"
#>
[CmdletBinding()]
param(
    [string]$Version = $env:VELM_VERSION,
    [string]$InstallDir = $(if ($env:VELM_INSTALL_DIR) { $env:VELM_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "velm\bin" }),
    [switch]$NoPathUpdate
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$Repo = "Nokky21/velm"

if ([Environment]::Is64BitOperatingSystem -eq $false) {
    throw "velm Windows release binaries require 64-bit Windows (x86_64)."
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    Write-Host "velm: checking latest GitHub release..."
    try {
        $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "velm-installer" }
        $Version = $release.tag_name
    } catch {
        throw "No published GitHub release found yet for $Repo. Build from source with: cargo install --path . --locked"
    }
}

if (-not $Version.StartsWith("v")) {
    $Version = "v$Version"
}

if ($Version -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z._-]+)?$') {
    throw "Invalid version tag: $Version"
}

$ArchiveName = "velm-$Version-windows-x86_64.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Version"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("velm-install-" + [System.Guid]::NewGuid().ToString("N"))

New-Item -ItemType Directory -Path $TmpDir -Force | Out-Null

try {
    $ArchivePath = Join-Path $TmpDir $ArchiveName
    $ChecksumPath = Join-Path $TmpDir "$ArchiveName.sha256"

    Write-Host "velm: downloading $ArchiveName..."
    Invoke-WebRequest -Uri "$BaseUrl/$ArchiveName" -OutFile $ArchivePath -UseBasicParsing
    Invoke-WebRequest -Uri "$BaseUrl/$ArchiveName.sha256" -OutFile $ChecksumPath -UseBasicParsing

    Write-Host "velm: verifying SHA-256 checksum..."
    $ExpectedHash = ((Get-Content -Path $ChecksumPath -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
    $ActualHash = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($ExpectedHash -ne $ActualHash) {
        throw "SHA-256 mismatch! expected=$ExpectedHash actual=$ActualHash"
    }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [System.IO.Compression.ZipFile]::OpenRead($ArchivePath)
    try {
        foreach ($entry in $zip.Entries) {
            $name = $entry.FullName
            if ($name -match '(^|[\\/])\.\.([\\/]|$)' -or $name -match '^[\\/]' -or $name -match '^[A-Za-z]:') {
                throw "Unsafe zip entry detected: $name"
            }
        }
    } finally {
        $zip.Dispose()
    }

    $ExtractDir = Join-Path $TmpDir "extracted"
    Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force

    $PayloadDir = Join-Path $ExtractDir "velm-$Version-windows-x86_64"
    if (-not (Test-Path $PayloadDir)) {
        $PayloadDir = $ExtractDir
    }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

    # Stop any running local velm server so the updated binary starts fresh.
    $existingVelm = Join-Path $InstallDir "velm.exe"
    if (Test-Path $existingVelm) {
        try {
            & $existingVelm server stop 2>$null | Out-Null
            Start-Sleep -Milliseconds 350
        } catch {
            # Ignore if server is not running.
        }
    }

    foreach ($bin in @("velm.exe", "term-ai.exe", "term-repos.exe", "term-sql.exe", "term-claude.exe")) {
        $src = Join-Path $PayloadDir $bin
        if (Test-Path $src) {
            $dst = Join-Path $InstallDir $bin
            $old = "$dst.old"
            if (Test-Path $old) {
                Remove-Item -Path $old -Force -ErrorAction SilentlyContinue
            }
            # Windows allows renaming a running .exe even when overwriting it directly is locked.
            if (Test-Path $dst) {
                try {
                    Move-Item -Path $dst -Destination $old -Force -ErrorAction Stop
                } catch {
                    # Fall through to direct copy if not locked.
                }
            }
            Copy-Item -Path $src -Destination $dst -Force
            if (Test-Path $old) {
                Remove-Item -Path $old -Force -ErrorAction SilentlyContinue
            }
        }
    }
    $psShellScript = Join-Path $PayloadDir "shell\term.ps1"
    if (Test-Path $psShellScript) {
        Copy-Item -Path $psShellScript -Destination (Join-Path $InstallDir "term.ps1") -Force
    }

    if (-not $NoPathUpdate) {
        $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
        $segments = if ($userPath) { $userPath -split ';' | Where-Object { $_ -ne '' } } else { @() }
        if ($segments -notcontains $InstallDir) {
            $newPath = ($segments + $InstallDir) -join ';'
            [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
            Write-Host "velm: added $InstallDir to your user PATH."
        }
        $sessionSegments = if ($env:Path) { $env:Path -split ';' | Where-Object { $_ -ne '' } } else { @() }
        if ($sessionSegments -notcontains $InstallDir) {
            $env:Path = "$InstallDir;$env:Path"
        }
    }

    $installedVer = ""
    try {
        $installedVer = (& (Join-Path $InstallDir "velm.exe") --version 2>$null | Select-Object -First 1)
    } catch {
        $installedVer = "velm $Version"
    }

    Write-Host ""
    Write-Host "Installed: $installedVer in $InstallDir"
    Write-Host "Next steps:"
    Write-Host "  1. Open velm:                 velm"
    Write-Host "  2. Connect Claude/Antigravity: velm connect"
    Write-Host "  3. PowerShell Ctrl+G + OSC:   Add-Content `$PROFILE '. ""$InstallDir\term.ps1""'"
    Write-Host "  4. Full command map:          velm overview"
} finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
