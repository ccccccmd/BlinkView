param([string] $Zig = 'zig.exe')
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
  & $Zig cc -target x86_64-windows-gnu -O3 -g0 -fno-stack-protector -fno-sanitize=all -Wall -Wextra -Ithird_party/libjpeg-turbo/include -c codec/jpeg.c -o codec/jpeg.o
  if ($LASTEXITCODE) { throw 'JPEG bridge build failed' }
  & $Zig ar rcs codec/libbvjpeg.a codec/jpeg.o
  if ($LASTEXITCODE) { throw 'JPEG bridge archive failed' }
  python assets/resource.py $Zig
  if ($LASTEXITCODE) { throw 'Resource conversion failed' }
} finally { Pop-Location }
