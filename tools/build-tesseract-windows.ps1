# The OCR engine for Windows (#507), as tools/build-tesseract-linux.sh does for Linux: tesseract.exe,
# x64, built with MSVC from the same sources (the same versions and SHA-256: change them in both),
# with the static C and C++ runtime (/MT, as EyeCanSee) and everything linked inside: it needs only
# DLLs of Windows. As on Linux: the legacy engine stays (--psm 0, osd.traineddata), no OpenMP, the
# AVX2, AVX-512, FMA and SSE 4.1 code chosen when the program starts, Leptonica with zlib, libpng and
# libjpeg-turbo only.
# Nothing is installed or uploaded. Needs the Visual Studio 2022 Build Tools, CMake and NASM, as
# EyeCanSee itself; curl and tar are those of Windows. Run from the repository's folder:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-tesseract-windows.ps1 [-Build 1]
#   -Build: 1, 2... a new archive of the same Tesseract. With CARGO_TARGET_DIR set, the archive goes
#   there instead of target\.
# Output: <target>\tesseract-windows\tesseract-windows-x64-<tesseract>-<build>.tar.gz (tesseract.exe,
# pdf.ttf, osd.traineddata, LICENSES-TESSERACT.txt), with the lines for src\component.rs at the end.
# ASCII only: Windows PowerShell 5.1 reads a file without a BOM in the system's code page.
param([string]$Build = "1")
$ErrorActionPreference = "Stop"
$Tesseract = "5.5.6"; $Leptonica = "1.87.0"; $Zlib = "1.4"; $Libpng = "1.6.59"; $Libjpeg = "3.2.2"
# Where each SHA-256 comes from: build-tesseract-linux.sh.
$TesseractSha256 = "0344a7f4dee60cb59aa3898537db71e704657e7ed5d1ab3d4abf21f15c8a6cdd"
$LeptonicaSha256 = "c73363397f96eb1295602bf44d708a994ad42046c791bf03ea0505d829bdb6a7"
$ZlibSha256 = "02dd159783677a749c04adbdd02b55b8a2bcc7e054f51b76b549199a916ad584"
$LibjpegSha256 = "6d47c2b56790451c118a7a5d6a905c7a0f0ca51ba7adeaf5321f576d95ed385a"
$LibpngSha256 = "86a3e4b501f7f50e392c4e456ea158893e9a595b1c63eb88c7bb9f6cf8772dad"
$TessdataFast = "88169441a5a6de8aa40939d709b3db1ab4270774"
$OsdSha256 = "9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff"

$Root = Split-Path -Parent $PSScriptRoot
$Target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root "target" }
$Dest = Join-Path $Target "tesseract-windows"
# Always the same folder, not one of the user's: its path ends up in the program (__FILE__). Short and
# without spaces. Forward slashes for CMake, which takes a backslash for an escape.
$B = "$env:SystemDrive/eyecansee-tesseract"
$P = "$B/prefix"
$Out = "$B/out"
if (Test-Path $B) { Remove-Item -Recurse -Force $B }
New-Item -ItemType Directory -Force $B, $Out, $Dest | Out-Null

# The program $name: in the Path, or where its installer puts it (a session over SSH may not have the
# user's Path).
function Tool([string]$name, [string]$usual) {
    $found = Get-Command "$name.exe" -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($found) { return $found.Source.Replace('\', '/') }
    if (Test-Path $usual) { return $usual.Replace('\', '/') }
    throw "$name is missing: it is not in the Path, nor at $usual"
}
# The compiler's environment (dumpbin too) from the Build Tools, as build-occt-windows.ps1.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "the Visual Studio Build Tools are missing" }
cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1], $matches[2]) }
}
$cmake = Tool "cmake" "$env:ProgramFiles\CMake\bin\cmake.exe"
$nasm = Tool "nasm" "$env:ProgramFiles\NASM\nasm.exe"
# Windows' own, by their paths: "curl" is another command in PowerShell 5.1, and Git has a tar that
# takes C: for the name of a computer.
$curl = "$env:SystemRoot\System32\curl.exe"
$tar = "$env:SystemRoot\System32\tar.exe"

# As tools/fetch.sh: nothing is left under $file unless it is whole and its SHA-256 matches.
function Fetch([string]$url, [string]$sha256, [string]$file) {
    & $curl -sSfL -o "$file.part" $url
    if ($LASTEXITCODE) { throw "${url}: download failed" }
    if ((Get-FileHash "$file.part" -Algorithm SHA256).Hash -ne $sha256) { Remove-Item "$file.part"; throw "${url}: SHA-256 mismatch" }
    Move-Item "$file.part" $file
}
Fetch "https://github.com/madler/zlib/releases/download/v$Zlib/zlib-$Zlib.tar.gz" $ZlibSha256 "$B/zlib.tar.gz"
Fetch "https://download.sourceforge.net/libpng/libpng-$Libpng.tar.gz" $LibpngSha256 "$B/libpng.tar.gz"
Fetch "https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/$Libjpeg/libjpeg-turbo-$Libjpeg.tar.gz" $LibjpegSha256 "$B/libjpeg.tar.gz"
Fetch "https://github.com/DanBloomberg/leptonica/releases/download/$Leptonica/leptonica-$Leptonica.tar.gz" $LeptonicaSha256 "$B/leptonica.tar.gz"
Fetch "https://github.com/tesseract-ocr/tesseract/archive/refs/tags/$Tesseract.tar.gz" $TesseractSha256 "$B/tesseract.tar.gz"
Fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TessdataFast/osd.traineddata" $OsdSha256 "$Out/osd.traineddata"
foreach ($f in "zlib", "libpng", "libjpeg", "leptonica", "tesseract") {
    & $tar -xzf "$B/$f.tar.gz" -C $B
    if ($LASTEXITCODE) { throw "$f.tar.gz is damaged" }
}

# A step's output goes to a log, shown only when it fails. "Continue" around it: what a program says on
# its standard error would stop the script in Windows PowerShell 5.1 (build-pdf-engine-windows.ps1).
function Quiet([string]$step, [string[]]$options) {
    $ErrorActionPreference = "Continue"
    & $cmake @options *> "$B/$step.log"
    $code = $LASTEXITCODE
    if ($code) { Get-Content "$B/$step.log" -Tail 60 | Out-Host; throw "$step failed with $code" }
}
# $source configured with $options, then its $goal built. The flags are CMake's own with these added:
#   /Gy /Gw: each function and each datum apart, so that the linker leaves out those nobody uses.
#   /DWIN32: given by CMake only when nobody sets the flags, and Tesseract needs it: without it, it reads
#   the picture and writes the PDF as texts, with their line ends changed.
$flags = "/DWIN32 /D_WINDOWS /Gy /Gw"
function Make([string]$name, [string]$source, [string[]]$options, [string]$goal = "INSTALL") {
    "== $name"
    Quiet "$name-configure" (@("-S", "$B/$source", "-B", "$B/$name-build", "-G", "Visual Studio 17 2022", "-A", "x64",
        "-DCMAKE_INSTALL_PREFIX=$P", "-DCMAKE_INSTALL_LIBDIR=lib", "-DCMAKE_PREFIX_PATH=$P", "-DBUILD_SHARED_LIBS=OFF",
        "-DCMAKE_POLICY_DEFAULT_CMP0091=NEW", "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded", "-DCMAKE_C_FLAGS=$flags") + $options)
    Quiet "$name-build" @("--build", "$B/$name-build", "--config", "Release", "--target", $goal, "--", "/m", "/v:minimal")
}

$withZlib = @("-DZLIB_LIBRARY=$P/lib/libzs.lib", "-DZLIB_INCLUDE_DIR=$P/include")
Make "zlib" "zlib-$Zlib" @("-DZLIB_BUILD_SHARED=OFF", "-DZLIB_BUILD_TESTING=OFF")
# Its settings as they come: otherwise made again by an awk, when there is one in the Path.
Make "libpng" "libpng-$Libpng" ($withZlib + @("-DPNG_SHARED=OFF", "-DPNG_TESTS=OFF", "-DPNG_TOOLS=OFF",
    "-DPNG_LIBCONF_HEADER=$B/libpng-$Libpng/scripts/pnglibconf.h.prebuilt"))
# BUILD: libjpeg-turbo writes the day of the build in itself otherwise.
Make "libjpeg" "libjpeg-turbo-$Libjpeg" @("-DENABLE_SHARED=OFF", "-DWITH_TURBOJPEG=OFF", "-DWITH_TOOLS=OFF", "-DWITH_TESTS=OFF",
    "-DREQUIRE_SIMD=ON", "-DCMAKE_ASM_NASM_COMPILER=$nasm", "-DBUILD=$Libjpeg")
# STRICT_CONF: a library not found stops the build.
Make "leptonica" "leptonica-$Leptonica" ($withZlib + @("-DSW_BUILD=OFF", "-DBUILD_PROG=OFF", "-DSTRICT_CONF=ON",
    "-DPNG_LIBRARY=$P/lib/libpng16_static.lib", "-DPNG_PNG_INCLUDE_DIR=$P/include",
    "-DJPEG_LIBRARY=$P/lib/jpeg-static.lib", "-DJPEG_INCLUDE_DIR=$P/include",
    "-DENABLE_GIF=OFF", "-DENABLE_TIFF=OFF", "-DENABLE_WEBP=OFF", "-DENABLE_OPENJPEG=OFF"))

# The one change to the sources: with MSVC Tesseract compiles a file with OpenMP also when it is off
# (for "omp simd"), and the program may then need vcomp140.dll, which Windows does not have.
$lists = "$B/tesseract-$Tesseract/CMakeLists.txt"
$openmp = ' -openmp:experimental'
$text = [System.IO.File]::ReadAllText($lists)
if (-not $text.Contains($openmp)) { throw "Tesseract's CMakeLists.txt has no $openmp any more: read it" }
[System.IO.File]::WriteAllText($lists, $text.Replace($openmp, ''))
# GRAPHICS_DISABLED and TESSERACT_DISABLE_DEBUG_FONTS: as on Linux. /DEPENDENTLOADFLAG: the DLLs it
# needs only from System32, as EyeCanSee (build.rs). /MAP: the names of what is in the program.
Make "tesseract" "tesseract-$Tesseract" @("-DLeptonica_DIR=$P/lib/cmake/leptonica",
    "-DDISABLED_LEGACY_ENGINE=OFF", "-DOPENMP_BUILD=OFF", "-DENABLE_NATIVE=OFF", "-DBUILD_TRAINING_TOOLS=OFF",
    "-DBUILD_TESTS=OFF", "-DGRAPHICS_DISABLED=ON", "-DDISABLE_TIFF=ON", "-DDISABLE_ARCHIVE=ON", "-DDISABLE_CURL=ON",
    "-DINSTALL_CONFIGS=OFF", "-DENABLE_CCACHE=OFF", "-DENABLE_PRECOMPILED_HEADERS=OFF",
    "-DCMAKE_CXX_FLAGS=$flags /EHsc /GR /DTESSERACT_DISABLE_DEBUG_FONTS",
    "-DCMAKE_EXE_LINKER_FLAGS=/OPT:REF /OPT:ICF /DEPENDENTLOADFLAG:0x800 /MAP:$B/tesseract.map") "tesseract"
foreach ($want in "HAVE_AVX2: ON", "HAVE_AVX512VNNI: ON", "HAVE_FMA: ON", "HAVE_SSE4_1: ON", "[DISABLED_LEGACY_ENGINE]: OFF", "[OPENMP_BUILD]: OFF") {
    if (-not (Select-String -Quiet -SimpleMatch $want "$B/tesseract-configure.log")) { throw "Tesseract is not configured with $want" }
}

$Engine = "$Out/tesseract.exe"
Copy-Item (Get-ChildItem "$B/tesseract-build/bin" -Recurse -Filter "tesseract.exe").FullName $Engine
# Its texts in UTF-8, whatever the system's code page (Windows 10 1903 or later): Tesseract takes the whole
# path of a language as a text, also when it is given a relative one (ModelFileName), and stopped at the
# first letter the code page does not have. Added to the manifest the linker made.
[System.IO.File]::WriteAllText("$B/utf8.manifest", @'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
</assembly>
'@)
mt.exe -nologo "-inputresource:$Engine;#1" -manifest "$B/utf8.manifest" "-outputresource:$Engine;#1"
if ($LASTEXITCODE) { throw "mt failed with $LASTEXITCODE" }
Copy-Item "$B/tesseract-$Tesseract/tessdata/pdf.ttf" $Out
# The map must be one with names, or its silence would say nothing.
if (-not (Select-String -Quiet -SimpleMatch "pixReadMemBmp" "$B/tesseract.map")) { throw "tesseract.map has not the names of Leptonica" }
if (Select-String -Quiet -SimpleMatch "l_byteaInitFromStream" "$B/tesseract.map") { throw "the program has Leptonica's l_byteaInitFromStream (CVE-2026-137063)" }
$deps = @(dumpbin /dependents $Engine | Select-String '\.dll' | ForEach-Object { $_.Line.Trim() })
"== needed: $($deps -join ', ')"
if (-not $deps) { throw "dumpbin does not say what the program needs" }
$odd = $deps | Where-Object { $_ -match '^(vcruntime|msvcp|ucrtbase|api-ms-win-crt|concrt|vcomp|libomp)' }
if ($odd) { throw "the program needs $($odd -join ', ')" }
$version = @(& $Engine --version)
$version
if ($LASTEXITCODE -or $version[0] -notlike "tesseract*$Tesseract*") { throw "the program does not say it is Tesseract $Tesseract" }
if ($version -match 'OpenMP') { throw "the program has OpenMP" }
# The legacy engine is there.
if (-not (@(& $Engine --help-extra) -match 'tesseract_only')) { throw "no legacy engine in the program" }
# As EyeCanSee asks it: a picture on its standard input, its data in the folder it is started in, here
# one whose name no code page has. The picture is white but for the bytes a text would lose on
# Windows: read as one it is cut short, and the program says something else.
$odd = "$B/with a space " + [char]0xE8 + [char]0x65E5
New-Item -ItemType Directory $odd | Out-Null
Copy-Item "$Out/osd.traineddata" $odd
$w, $h = 400, 200
$bmp = New-Object System.IO.MemoryStream
$write = New-Object System.IO.BinaryWriter $bmp
$write.Write([byte[]](0x42, 0x4D))
foreach ($n in (54 + $w * $h), 0, 54, 40, $w, $h, 0x00080001, 0, 0, 0, 0, 0, 0) { $write.Write([int32]$n) }
$white = New-Object byte[] ($w * $h)
for ($i = 0; $i -lt $white.Length; $i++) { $white[$i] = 0xFF }
$white[0] = 0x1A; $white[1] = 0x0D; $white[2] = 0x0A; $white[3] = 0x1A
$write.Write($white)
[System.IO.File]::WriteAllBytes("$B/blank.bmp", $bmp.ToArray())
Push-Location $odd
cmd /c "..\out\tesseract.exe - - --tessdata-dir . --dpi 300 --psm 0 < ..\blank.bmp 2> ..\blank.txt"
Pop-Location
$said = Get-Content -Raw "$B/blank.txt"
if ($said -notmatch 'Too few characters' -or $said -match 'Error in|Failed loading') { throw "a blank picture is not read as one: $said" }
"== it reads a picture, in a folder with any name"

# Licences, in one flat file (component::untar keeps plain files only, no folders).
$bar = "=" * 78
$sb = [System.Text.StringBuilder]::new()
function Line([string]$text) { [void]$sb.Append($text + "`n") }
function Part([string]$title) { Line "`n$bar`n$title`n$bar`n" }
function Text([string]$file) { Line ([System.IO.File]::ReadAllText("$B/$file").Replace("`r`n", "`n").TrimEnd()) }
Line "Tesseract $Tesseract for EyeCanSee`n$bar`n"
Line "The program tesseract.exe, built by EyeCanSee's tools/build-tesseract-windows.ps1"
Line "(https://github.com/IoSonoPiero/eyecansee) from the sources of the projects below, all linked"
Line "inside it. They are unchanged, but for the option -openmp:experimental, which the script takes"
Line "out of Tesseract's CMakeLists.txt. pdf.ttf is Tesseract's. osd.traineddata is the file of"
Line "https://github.com/tesseract-ocr/tessdata_fast at commit"
Line "$TessdataFast, under the same licence as Tesseract."
Part "Tesseract $Tesseract, and osd.traineddata: Apache License 2.0`nhttps://github.com/tesseract-ocr/tesseract/archive/refs/tags/$Tesseract.tar.gz"
Text "tesseract-$Tesseract/LICENSE"
Line "`n--- AUTHORS`n"
Text "tesseract-$Tesseract/AUTHORS"
Part "Leptonica $Leptonica`nhttps://github.com/DanBloomberg/leptonica/releases/tag/$Leptonica"
Text "leptonica-$Leptonica/leptonica-license.txt"
Part "libjpeg-turbo $Libjpeg`nhttps://github.com/libjpeg-turbo/libjpeg-turbo/releases/tag/$Libjpeg`nThis software is based in part on the work of the Independent JPEG Group."
Text "libjpeg-turbo-$Libjpeg/LICENSE.md"
Line "`n--- README.ijg`n"
Text "libjpeg-turbo-$Libjpeg/README.ijg"
Part "libpng $Libpng`nhttps://download.sourceforge.net/libpng/libpng-$Libpng.tar.gz"
Text "libpng-$Libpng/LICENSE"
Part "zlib $Zlib`nhttps://github.com/madler/zlib/releases/tag/v$Zlib"
Text "zlib-$Zlib/LICENSE"
[System.IO.File]::WriteAllText("$Out/LICENSES-TESSERACT.txt", $sb.ToString(), [System.Text.UTF8Encoding]::new($false))

$Name = "tesseract-windows-x64-$Tesseract-$Build.tar.gz"
$Tgz = Join-Path $Dest $Name
if (Test-Path $Tgz) { Remove-Item $Tgz }
& $tar -czf $Tgz -C $Out .
if ($LASTEXITCODE) { throw "tar failed with $LASTEXITCODE" }
# What component.rs reads back: every entry a plain file at the top ("./name"), nothing else.
$listed = @(& $tar -tzf $Tgz | Where-Object { $_ -ne "./" -and $_ -ne "." } | ForEach-Object { $_ -replace '^\./', '' } | Sort-Object)
if (($listed -join ' ') -ne "LICENSES-TESSERACT.txt osd.traineddata pdf.ttf tesseract.exe") { throw "the archive has: $($listed -join ', ')" }
Get-ChildItem $Out | Format-Table Name, Length
$hash = (Get-FileHash -Algorithm SHA256 $Tgz).Hash.ToLowerInvariant()
$size = (Get-Item $Tgz).Length
"== $Tgz"
"== for src\component.rs (OCR, Windows)"
"    version: `"$Tesseract-$Build`","
"    file: `"tesseract.exe`","
"    url: `"https://github.com/IoSonoPiero/eyecansee/releases/download/components/$Name`","
"    archive: true,"
"    sha256: `"$hash`","
"    size: $($size.ToString('N0', [Globalization.CultureInfo]::InvariantCulture).Replace(',', '_')),"
Remove-Item -Recurse -Force $B
