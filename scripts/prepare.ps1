# Prepare generated resources and the verified JPEG import. No machine-wide install.
param(
  [string]$Archive,
  [string]$JpegSource,
  [string]$Zig='zig.exe',
  [string]$SevenZip="$env:ProgramFiles\7-Zip\7z.exe"
)
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $hash='da30481f9f180f45a8305c4599d899e7c15f5fdaf1b56113b46ea0f9b0661c04'
    $url='https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/3.2.2/libjpeg-turbo-3.2.2-gcc-x64.exe'
    New-Item -ItemType Directory -Force -Path .local,third_party\libjpeg-turbo\include,tests\samples | Out-Null
    if (!$Archive) {
        $Archive=Join-Path (Get-Location) '.local\libjpeg-turbo-3.2.2-gcc-x64.exe'
        if (!(Test-Path -LiteralPath $Archive)) {
            Invoke-WebRequest -Uri $url -OutFile $Archive
        }
    }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $Archive).Hash -ne $hash) { throw 'Unexpected libjpeg-turbo archive checksum' }
    & $SevenZip x '-aoa' '-o.local\jpeg-3.2.2' $Archive | Out-Null
    if ($LASTEXITCODE) { throw 'JPEG archive extraction failed' }
    $unpacked='.local\jpeg-3.2.2'
    $out='third_party\libjpeg-turbo'
    Copy-Item -LiteralPath "$unpacked\lib\libjpeg.a","$unpacked\doc\LICENSE.md","$unpacked\doc\README.ijg" -Destination $out
    foreach ($header in 'jconfig.h','jpeglib.h','jerror.h','jmorecfg.h') {
        Copy-Item -LiteralPath "$unpacked\include\$header" -Destination "$out\include"
    }
    # Build the same upstream sequential decoder with BMI2 enabled. Only
    # the six required files from the matching source release are unpacked.
    $name='libjpeg-turbo-3.2.2.tar.gz'
    if (!$JpegSource) {
        $JpegSource=Join-Path (Get-Location) ".local\$name"
        if (!(Test-Path -LiteralPath $JpegSource)) {
            Invoke-WebRequest "https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/3.2.2/$name" -OutFile $JpegSource
        }
    }
    $digest='6d47c2b56790451c118a7a5d6a905c7a0f0ca51ba7adeaf5321f576d95ed385a'
    if ((Get-FileHash -LiteralPath $JpegSource).Hash -ne $digest) { throw 'Unexpected JPEG source checksum' }
    $files='jinclude.h','jdhuff.c','jdhuff.h','jpegint.h','jstdhuff.c','jpegapicomp.h' |
        ForEach-Object { "libjpeg-turbo-3.2.2/src/$_" }
    & tar.exe -xzf $JpegSource -C "$out\include" --strip-components 2 @files
    if ($LASTEXITCODE) { throw 'JPEG source extraction failed' }
    # jconfig.h comes from the binary distribution. These are the internal
    # build settings used by this module on the 64-bit LLVM target.
    Set-Content -LiteralPath "$out\include\jconfigint.h" -Encoding ascii -Value @(
        '#define SIZEOF_SIZE_T 8'
        '#define INLINE __inline__ __attribute__((always_inline))'
    )
    # The icon compiler rasterizes our own SVG paths locally.
    node assets/render.cjs --jpeg-bench
    if ($LASTEXITCODE) { throw 'Install playwright-core with Chromium or point PWCORE at an existing install' }
    & .\rebuild-codec.ps1 -Zig $Zig
    python scripts/fixtures.py --variants
    if ($LASTEXITCODE) { throw 'Synthetic fixtures failed' }
} finally { Pop-Location }
