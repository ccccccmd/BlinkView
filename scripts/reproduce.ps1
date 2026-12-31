# Rebuild a release from a clean Git export using the Rust GNU host and Zig.
param(
    [Parameter(Mandatory=$true)][int64]$Epoch,
    [string]$Zig='zig.exe',
    [string]$Archive,
    [string]$JpegSource,
    [string]$SevenZip="$env:ProgramFiles\7-Zip\7z.exe",
    [string]$ExpectedSha256,
    [switch]$Offline,
    [switch]$HeapProbe,
    [switch]$Check
)
$ErrorActionPreference='Stop'
$settings=@('PATH','BLINKVIEW_ZIG','CC_x86_64_pc_windows_gnu','AR_x86_64_pc_windows_gnu',
            'SOURCE_DATE_EPOCH','CARGO_ENCODED_RUSTFLAGS')
$old=@{}
foreach ($key in $settings) {
    $old[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
}
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $env:BLINKVIEW_ZIG=(Get-Command $Zig -CommandType Application).Source
    $env:SOURCE_DATE_EPOCH=$Epoch.ToString()
    $sysroot=(& rustc --print sysroot)
    if ($LASTEXITCODE) { throw 'Missing Rust compiler' }
    # Panic locations in dependencies may retain the local user profile even
    # when symbols are stripped. Use virtual roots, including paths with spaces.
    $cargoHome=if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $cargoHome=[IO.Path]::GetFullPath($cargoHome).TrimEnd('\')
    $project=(Get-Location).Path
    # A system MinGW on PATH can disable rustc's automatic use of its bundled
    # CRT and import libraries. Keep the helper and Cargo on the same runtime.
    $runtimeFlag='-Clink-self-contained=yes'
    $env:CARGO_ENCODED_RUSTFLAGS=@(
        $runtimeFlag,
        # Viewer errors use HRESULTs, never COM error descriptions.
        '--cfg=windows_slim_errors',
        "--remap-path-prefix=$project=/blinkview",
        "--remap-path-prefix=$sysroot=/rust",
        "--remap-path-prefix=$cargoHome=/cargo"
    ) -join [char]31
    $binutils=Join-Path $sysroot 'lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained'
    $adapters=(New-Item -ItemType Directory -Force -Path '.local\build-tools').FullName
    $env:PATH="$adapters;$binutils;$env:PATH"
    $env:CC_x86_64_pc_windows_gnu=Join-Path $adapters 'zig-cc.exe'
    $env:AR_x86_64_pc_windows_gnu=Join-Path $adapters 'zig-ar.exe'
    & rustc --edition=2024 $runtimeFlag scripts/zig_driver.rs -o $env:CC_x86_64_pc_windows_gnu
    if ($LASTEXITCODE) { throw 'Zig driver build failed' }
    foreach ($name in 'zig-ar.exe','as.exe') {
        Copy-Item -LiteralPath $env:CC_x86_64_pc_windows_gnu -Destination (Join-Path $adapters $name)
    }
    # GNU dlltool resolves as.exe next to its own executable. Keep both in the
    # temporary project folder so the installed toolchain remains untouched.
    Copy-Item -LiteralPath (Join-Path $binutils 'dlltool.exe') -Destination $adapters
    if ($Offline -and !$Archive) {
        $Archive=(Resolve-Path -LiteralPath '.local\libjpeg-turbo-3.2.2-gcc-x64.exe').Path
    }
    if ($Offline -and !$JpegSource) {
        $JpegSource=(Resolve-Path -LiteralPath '.local\libjpeg-turbo-3.2.2.tar.gz').Path
    }
    & .\scripts\prepare.ps1 -Zig $env:BLINKVIEW_ZIG -Archive $Archive -JpegSource $JpegSource -SevenZip $SevenZip
    $flags=@('--release','--locked')
    if ($Offline) { $flags+='--offline' }
    if ($Check) {
        & cargo fmt --all -- --check
        if ($LASTEXITCODE) { throw 'Formatting check failed' }
        & cargo clippy @flags --all-targets -- -D warnings
        if ($LASTEXITCODE) { throw 'Clippy failed' }
    }
    & cargo test @flags
    if ($LASTEXITCODE) { throw 'Release tests failed' }
    # GNU ld sorts PE import sections by archive path. Keep these imports
    # after release\deps in the same target directory even on another drive.
    $target=if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $imports=(New-Item -ItemType Directory -Force -Path (Join-Path $target 'runtime-imports')).FullName
    $runtime=Join-Path $sysroot 'lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained'
    foreach ($name in 'libkernel32.a','libmsvcrt.a','libntdll.a') {
        Copy-Item -LiteralPath (Join-Path $runtime $name) -Destination $imports
    }
    if ($HeapProbe) { $flags+=@('--features','heap-probe') }
    & cargo rustc @flags --bin BlinkView -- "-Lnative=$imports"
    if ($LASTEXITCODE) { throw 'Release build failed' }
    $digest=Get-FileHash -LiteralPath (Join-Path $target 'release\BlinkView.exe') -Algorithm SHA256
    if ($ExpectedSha256 -and $digest.Hash -ne $ExpectedSha256) {
        throw "Binary checksum differs: $($digest.Hash)"
    }
    $digest
} finally {
    foreach ($key in $settings) {
        [Environment]::SetEnvironmentVariable($key,$old[$key],'Process')
    }
    Pop-Location
}
