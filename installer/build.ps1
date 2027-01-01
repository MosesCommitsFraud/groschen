# Builds the installer: installer\out\Groschen-Setup-<version>.exe. The version is the one in Cargo.toml.
#   -SkipCargo   takes target\release\groschen.exe as it is
#   -Older       also packs the same program as version 0.0.1, for test.ps1
# Needs NSIS 3 (winget install NSIS.NSIS).
param([switch]$SkipCargo, [switch]$Older)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $PSScriptRoot "out"
$stage = Join-Path $out "stage"
# a native tool that writes to stderr has not failed
function Invoke-Native([scriptblock]$Block) {
    $before = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try { & $Block 2>&1 | ForEach-Object { "$_" } } finally { $ErrorActionPreference = $before }
    if ($LASTEXITCODE -ne 0) { throw "Failed: $Block" }
}

Push-Location $root
try {
    $version = ((cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json).packages | Where-Object name -eq "groschen").version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "'$version' is not a version like 1.2.3." }
    Write-Host "Version $version"
    if (-not $SkipCargo) {
        # with the C runtime inside, a fresh Windows needs nothing else
        $env:RUSTFLAGS = "-C target-feature=+crt-static"
        Invoke-Native { cargo build --release -p groschen --bin groschen --locked }
    }

    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
    $licenses = Join-Path $stage "Lizenzen"
    New-Item -ItemType Directory -Force $licenses | Out-Null
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }
    $exe = Join-Path $stage "Groschen.exe"
    Copy-Item (Join-Path $target "release\groschen.exe") $exe
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
    if ($text -match 'VCRUNTIME140|MSVCP140') { throw "The program needs the Visual C++ runtime, which a fresh Windows does not have." }

    Copy-Item (Join-Path $root "LICENSE*") $licenses
    Copy-Item (Join-Path $root "crates\app\assets\icons\LICENSE.txt") (Join-Path $licenses "Phosphor Icons.txt")
    Copy-Item (Join-Path $root "crates\export\fonts\OFL-IBMPlexSans.txt") (Join-Path $licenses "IBM Plex Sans.txt")
    Copy-Item (Join-Path $root "crates\app\assets\fonts\OFL-FamiljenGrotesk.txt") (Join-Path $licenses "Familjen Grotesk.txt")
    Copy-Item (Join-Path $root "crates\app\assets\fonts\OFL-GeistMono.txt") (Join-Path $licenses "Geist Mono.txt")
    $all = (cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json).packages
    $all | Where-Object { $_.source } | Sort-Object name | ForEach-Object { "$($_.name) $($_.version): $($_.license)  $($_.repository)" } | Set-Content -Encoding UTF8 (Join-Path $licenses "Rust-Pakete.txt")
} finally { Pop-Location }

$makensis = @((Get-Command makensis -ErrorAction SilentlyContinue).Source, "${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe") | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $makensis) { throw "NSIS is missing: winget install NSIS.NSIS" }
$icon = Join-Path $root "assets\icon.ico"
function Pack([string]$Version, [string]$File) {
    Invoke-Native { & $makensis /V2 /WX "/DVERSION=$Version" "/DVERSION_QUAD=$Version.0" "/DSTAGE_DIR=$stage" "/DOUT_FILE=$File" "/DICON=$icon" (Join-Path $PSScriptRoot "groschen.nsi") }
    Write-Host "$File ($([math]::Round((Get-Item $File).Length / 1MB, 1)) MB)"
}
Pack $version (Join-Path $out "Groschen-Setup-$version.exe")
if ($Older) { Pack "0.0.1" (Join-Path $out "Groschen-Setup-0.0.1.exe") }
