param([string] $Zig = 'zig.exe')
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
  $include = 'third_party/libjpeg-turbo/include'
  $flags = @('-target', 'x86_64-windows-gnu', '-O3', '-g0', '-fno-stack-protector',
             '-fno-sanitize=all', '-Wall', '-Wextra', "-I$include")
  & $Zig cc @flags -c codec/jpeg.c -o codec/jpeg.o
  if ($LASTEXITCODE) { throw 'JPEG bridge build failed' }
  # Only this object requires BMI2. Keep all four globals private to
  # the extra decoder so the original archive stays intact.
  $names = @('-Djinit_huff_decoder=bv_init_bmi2', '-Djpeg_make_d_derived_tbl=bv_tables_bmi2',
             '-Djpeg_fill_bit_buffer=bv_fill_bmi2', '-Djpeg_huff_decode=bv_decode_bmi2')
  & $Zig cc @flags -mbmi2 @names -c "$include/jdhuff.c" -o .local/huffman.o
  if ($LASTEXITCODE) { throw 'BMI2 decoder build failed' }
  & $Zig ar rcs codec/libbvjpeg.a codec/jpeg.o .local/huffman.o
  if ($LASTEXITCODE) { throw 'JPEG bridge archive failed' }
  python assets/resource.py $Zig
  if ($LASTEXITCODE) { throw 'Resource conversion failed' }
} finally { Pop-Location }
