# Native build. Run in a fresh PowerShell 7 process on Windows ARM64.
# The MSVC environment and the static CRT flags are local to that process.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Join-Path $PSScriptRoot '..')
$env:PYTHONUTF8 = '1'
$target = 'aarch64-pc-windows-msvc'
$version = & rustc -vV
if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'Arm64' -or
        $version -notcontains "host: $target" -or $version -notcontains 'release: 1.101.0') {
    throw "Use Windows ARM64 and Rust 1.101.0 for $target. See BUILD.md."
}
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.ARM64 -property installationPath
if (!$vs) { throw 'Install Visual Studio ARM64 C++ tools and the Windows SDK.' }
& "$vs\Common7\Tools\Launch-VsDevShell.ps1" -Arch arm64 -SkipAutomaticLocation
if ($env:VSCMD_ARG_TGT_ARCH -ne 'arm64') { throw 'MSVC is not targeting ARM64.' }

$out = '.local\arm64'
New-Item -ItemType Directory -Force -Path $out,tests\samples | Out-Null
$name = 'libjpeg-turbo-3.2.2-vc-arm64.exe'
$archive = Join-Path $out $name
if (!(Test-Path -LiteralPath $archive)) {
    & curl.exe --fail --silent --show-error --location --proto '=https' --proto-redir '=https' `
        --retry 3 --connect-timeout 25 --max-time 180 --output $archive `
        "https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/3.2.2/$name"
}
if ((Get-FileHash -LiteralPath $archive).Hash -ne '7b9d076f665a59e52d5be283f231e7364937e2cc343f9e9fa4579bed833fdd7e') {
    throw "Unexpected hash for $name"
}
& 7z.exe x $archive "-o$out\jpeg" -aoa -bso0
Copy-Item -LiteralPath "$out\jpeg\lib\jpeg-static.lib" -Destination $out
$notices = 'third_party\libjpeg-turbo'
New-Item -ItemType Directory -Force -Path $notices | Out-Null
Copy-Item -LiteralPath "$out\jpeg\doc\LICENSE.md","$out\jpeg\doc\README.ijg" -Destination $notices
& cl.exe /nologo /std:c11 /O2 /MT /W3 /D_CRT_SECURE_NO_WARNINGS "/I$out\jpeg\include" /c codec\jpeg.c "/Fo$out\jpeg.obj"
& lib.exe /nologo /MACHINE:ARM64 "/OUT:$out\bvjpeg.lib" "$out\jpeg.obj"

& npm.cmd ci --ignore-scripts --prefix scripts
$env:PWCORE = (Resolve-Path 'scripts\node_modules\playwright-core').Path
& node assets/render.cjs --edge --jpeg-bench
& python -B assets/resource.py --arm64
& python -B scripts/fixtures.py --encoder "$out\jpeg\bin\cjpeg.exe" --variants

# Match the static CRT used by jpeg-static.lib, including its FILE handles.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$sysroot = & rustc --print sysroot
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static',
    '-Clink-arg=/Brepro',
    '--cfg=windows_slim_errors',
    "--remap-path-prefix=$PWD=/blinkview",
    "--remap-path-prefix=$sysroot=/rust",
    "--remap-path-prefix=$cargoHome=/cargo"
) -join [char]31
$flags = @('--release', '--locked', '--target', $target)
& cargo fmt --all -- --check
& cargo clippy @flags --all-targets -- -D warnings
& cargo test @flags
& cargo build @flags --bin BlinkView
