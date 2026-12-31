# One Windows build path for a local checkout and GitHub Actions.
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$Arm64,
    [switch]$Offline,
    [string]$ToolCache,
    [string]$SevenZip="$env:ProgramFiles\7-Zip\7z.exe",
    [int64]$Epoch=1798586510,
    [string]$ExpectedSha256
)

$ErrorActionPreference = 'Stop'
$previousPWCore = $env:PWCORE
$previousUtf8 = $env:PYTHONUTF8

function Get-BuildInput([string]$Name, [string]$Url, [string]$Hash) {
    $path = Join-Path $ToolCache $Name
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
        if ($Offline) { throw "Missing offline build input: $Name" }
        Write-Host "Fetching $Name"
        $part = "$path.$PID.part"
        & curl.exe --fail --silent --show-error --location --proto '=https' --proto-redir '=https' `
            --retry 3 --connect-timeout 25 --max-time 300 --output $part $Url
        if ($LASTEXITCODE) { throw "Could not download $Name" }
        if ((Get-FileHash -LiteralPath $part).Hash -ne $Hash) { throw "Unexpected hash for $Name" }
        Move-Item -LiteralPath $part -Destination $path
    }
    if ((Get-FileHash -LiteralPath $path).Hash -ne $Hash) { throw "Unexpected hash for $Name" }
    return $path
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    $env:PYTHONUTF8 = '1'
    $arch = if ($Arm64) { 'arm64' } else { 'x64' }
    $targetHost = if ($Arm64) { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-gnu' }
    $version = & rustc -vV
    if ($LASTEXITCODE -or $version -notcontains "host: $targetHost" -or
            $version -notcontains 'release: 1.101.0') {
        throw "Use Rust 1.101.0 for $targetHost. See BUILD.md."
    }
    if (!(Test-Path -LiteralPath $SevenZip -PathType Leaf)) { throw "Missing 7-Zip: $SevenZip" }
    if (!$ToolCache) { $ToolCache = '.local\downloads' }
    $ToolCache = (New-Item -ItemType Directory -Force -Path $ToolCache).FullName
    $nsis = Get-BuildInput 'nsis-3.13-setup.exe' `
        'https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/nsis-3.13-setup.exe/download' `
        'db9a1038bbc0e53fef24f423fd609979bd578e942f1be1198db186d1c42652a3'
    & $SevenZip x $nsis '-o.local\nsis' -aoa -bso0
    if ($LASTEXITCODE) { throw 'NSIS extraction failed' }
    $compiler = (Resolve-Path -LiteralPath '.local\nsis\makensis.exe').Path
    if ($Arm64) {
        if ($Offline -or $ExpectedSha256 -or $env:CARGO_TARGET_DIR) {
            throw 'Use a clean ARM64 build with the default target directory.'
        }
        $rust = Get-BuildInput 'rust-std-1.101.0-aarch64-pc-windows-msvc.tar.xz' `
            'https://static.rust-lang.org/dist/2026-12-24/rust-std-1.101.0-aarch64-pc-windows-msvc.tar.xz' `
            'e775fd7d0900a0c5f9ac34914cc02bc984d195d764c09459b76c1b56fc84ba99'
        & pwsh -NoProfile -File .\scripts\arm64.ps1
        if ($LASTEXITCODE) { throw 'ARM64 build failed' }
        $exe = "target\$targetHost\release\BlinkView.exe"
        & python -B bench/arm64.py $exe
        if ($LASTEXITCODE) { throw 'Expected a native ARM64 viewer' }
    } else {
        $zigWheel = Get-BuildInput 'ziglang-0.14.1-py3-none-win_amd64.whl' `
            'https://files.pythonhosted.org/packages/9d/53/b15661c6f4442c0e1ec1223c17f7a47e5cc108cb171bbdadbc675479582d/ziglang-0.14.1-py3-none-win_amd64.whl' `
            'e4f7e089a44d5ce34181853a90cdb8456e63c6640f5d44b844a117055326c375'
        $rust = Get-BuildInput 'rust-std-1.101.0-x86_64-pc-windows-gnu.tar.xz' `
            'https://static.rust-lang.org/dist/2026-12-24/rust-std-1.101.0-x86_64-pc-windows-gnu.tar.xz' `
            '5ea6ae34ad54afa4a0c1a754777b1158672b4dba4e6f903f50c8e4d4616b306d'
        $jpeg = Get-BuildInput 'libjpeg-turbo-3.2.2-gcc-x64.exe' `
            'https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/3.2.2/libjpeg-turbo-3.2.2-gcc-x64.exe' `
            'da30481f9f180f45a8305c4599d899e7c15f5fdaf1b56113b46ea0f9b0661c04'
        $jpegSource = Get-BuildInput 'libjpeg-turbo-3.2.2.tar.gz' `
            'https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/3.2.2/libjpeg-turbo-3.2.2.tar.gz' `
            '6d47c2b56790451c118a7a5d6a905c7a0f0ca51ba7adeaf5321f576d95ed385a'
        & python -m zipfile -e $zigWheel '.local\zig'
        if ($LASTEXITCODE) { throw 'Zig extraction failed' }
        if (!$env:PWCORE) {
            if (!$Offline) {
                & npm.cmd ci --ignore-scripts --prefix scripts
                if ($LASTEXITCODE) { throw 'npm ci failed' }
                & node scripts/node_modules/playwright-core/cli.js install chromium
                if ($LASTEXITCODE) { throw 'Chromium installation failed' }
            }
            $env:PWCORE = (Resolve-Path -LiteralPath 'scripts\node_modules\playwright-core').Path
        }

        $options = @{
            Zig = (Resolve-Path -LiteralPath '.local\zig\ziglang\zig.exe').Path
            Archive = $jpeg
            JpegSource = $jpegSource
            SevenZip = $SevenZip
            Epoch = $Epoch
            Offline = $Offline
            Check = $Check
            ExpectedSha256 = $ExpectedSha256
        }
        & .\scripts\reproduce.ps1 @options
        $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
        $exe = Join-Path $target 'release\BlinkView.exe'
    }
    $appVersion = (& python -c "import tomllib; print(tomllib.load(open('Cargo.toml','rb'))['package']['version'])")
    if ($LASTEXITCODE) { throw 'Cannot determine package version' }
    $prefix = "dist\BlinkView-v$appVersion-win-$arch"
    $zip = "$prefix.zip"
    $setup = "$prefix-Setup.exe"

    & python scripts/package.py --arch $arch --exe $exe --rust-notices $rust --out dist
    if ($LASTEXITCODE) { throw 'Portable packaging failed' }
    $hash = (Get-FileHash -LiteralPath $zip).Hash
    & python scripts/installer.py --package $zip --sha256 $hash --makensis $compiler --out dist
    if ($LASTEXITCODE) { throw 'Installer packaging failed' }
    if ($Check) {
        & python scripts/test_installer.py --package $zip --makensis $compiler
        if ($LASTEXITCODE) { throw 'Installer integration checks failed' }
    }
    $manifest = foreach ($file in $setup, $zip) {
        (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant() + '  ' + (Split-Path -Leaf $file)
    }
    $manifest | Set-Content -LiteralPath 'dist\SHA256SUMS.txt' -Encoding ascii
    $manifest
} finally {
    $env:PWCORE = $previousPWCore
    $env:PYTHONUTF8 = $previousUtf8
    Pop-Location
}
