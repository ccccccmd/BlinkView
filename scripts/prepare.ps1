# Prepare generated resources and the verified JPEG import. No machine-wide install.
param(
  [string]$Archive,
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
    # The icon compiler rasterizes our own SVG paths locally.
    node assets/render.cjs --jpeg-bench
    if ($LASTEXITCODE) { throw 'Install playwright-core with Chromium or point PWCORE at an existing install' }
    & .\rebuild-codec.ps1 -Zig $Zig
    python scripts/fixtures.py --variants
    if ($LASTEXITCODE) { throw 'Synthetic fixtures failed' }
} finally { Pop-Location }
