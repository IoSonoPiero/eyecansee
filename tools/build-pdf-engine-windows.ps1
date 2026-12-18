# The PDF engine add-on for Windows (#396), as tools/build-pdf-engine-linux.sh does for Linux: our
# engine program (pdf-engine\, static C runtime as EyeCanSee: .cargo\config.toml) with pdfium.dll
# next to it, from the official binaries of bblanchon/pdfium-binaries, and LICENSES-PDF.txt, all in
# one folder (component::untar keeps plain files only). Packed as the release "components" wants it,
# with the lines for src\component.rs printed at the end. Nothing is uploaded.
# Needs Rust (MSVC) and the Visual Studio Build Tools, as EyeCanSee. Run from the repository's folder:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-pdf-engine-windows.ps1 [-Build 1]
#   -Build: 1, 2... a new archive of the same PDFium. With CARGO_TARGET_DIR set, the build goes there.
# Output: target\pdf-engine-windows\pdf-engine-windows-x64-<pdfium>-<build>.tar.gz
param([string]$Build = "1")
$ErrorActionPreference = "Stop"
# PDFium chromium/8206, the same version as build-pdf-engine-linux.sh: the SHA-256 GitHub gives for the
# release's file. To update: version and SHA-256 here and there, then a new `version` in component.rs.
$Pdfium = "8206"
$PdfiumSha256 = "6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489"
$Engine = "eyecansee-pdf-engine.exe"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$Dest = Join-Path $Root "target\pdf-engine-windows"
$B = Join-Path $env:TEMP "eyecansee-pdf-engine-$Pdfium"
$Out = Join-Path $Dest "files"
foreach ($d in $B, $Out) { if (Test-Path $d) { Remove-Item -Recurse -Force $d } }
New-Item -ItemType Directory -Force $B, $Out | Out-Null
# The compiler's environment (link, dumpbin) from the Build Tools, as build-occt-windows.ps1.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1], $matches[2]) }
}

$tgz = Join-Path $B "pdfium.tgz"
# Downloaded under another name first: an interrupted download is not taken for a whole one.
Invoke-WebRequest "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$Pdfium/pdfium-win-x64.tgz" -OutFile "$tgz.part"
if ((Get-FileHash "$tgz.part" -Algorithm SHA256).Hash -ne $PdfiumSha256) { Remove-Item "$tgz.part"; throw "PDFium: SHA-256 mismatch" }
Move-Item "$tgz.part" $tgz
New-Item -ItemType Directory "$B\pdfium" | Out-Null
tar -xzf $tgz -C "$B\pdfium"
if ($LASTEXITCODE) { throw "the PDFium archive is damaged" }
if (-not (Select-String -Quiet -Pattern "^BUILD=$Pdfium$" "$B\pdfium\VERSION")) { throw "PDFium's VERSION is not $Pdfium" }

# The build in target\pdf-engine-windows\build unless CARGO_TARGET_DIR says otherwise: not in
# pdf-engine\target, which git would see as a change to the engine.
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $Dest "build" }
$target = $env:CARGO_TARGET_DIR
# Profile `dist` as EyeCanSee's packages: fat LTO, stripped. From the repository's folder, so that
# .cargo\config.toml (static C runtime) applies.
cargo build --locked --profile dist --manifest-path pdf-engine\Cargo.toml
if ($LASTEXITCODE) { throw "cargo build failed with $LASTEXITCODE" }
Copy-Item "$target\dist\$Engine" $Out
Copy-Item "$B\pdfium\bin\pdfium.dll" $Out
# Only system DLLs: the static C runtime in both (pdfium.dll 8193 imports KERNEL32, ADVAPI32, GDI32
# and USER32 only, seen with objdump on 6/12/2026).
foreach ($f in $Engine, "pdfium.dll") {
    $deps = dumpbin /dependents "$Out\$f" 2>$null | Select-String '\.dll' | ForEach-Object { $_.Line.Trim() }
    "== $f needs: $($deps -join ', ')"
    $odd = $deps | Where-Object { $_ -match '^(vcruntime|msvcp|ucrtbase|api-ms-win-crt)' }
    if ($odd) { throw "$f needs the C runtime: $($odd -join ', ')" }
}

# Licences, in one flat file: ours, PDFium's and those of what is inside it, the engine's crates
# (hayro with the 14 Foxit fonts of PDFium and its ICC profiles, pdfium-render...).
$pdfiumLicences = @(Get-ChildItem "$B\pdfium\licenses" -File | Sort-Object Name)
# 18 on 8193 and 8206 (pdfium.txt and 17 of what it contains): one more or less is a change to read first.
if ($pdfiumLicences.Count -ne 18) { throw "PDFium has $($pdfiumLicences.Count) licence files, not 18: read them" }
# 91 crates on 7/12/2026: EyeCanSee's minimum of 100 is not the engine's.
& "$PSScriptRoot\third-party-licenses.ps1" -Project pdf-engine -Out "$B\crates.txt" -Features "--locked" -Program eyecansee-pdf-engine -MinCrates 60
if (-not (Test-Path "$B\crates.txt")) { throw "the crates' licences were not made" }
# "Continue" around cargo: what it writes on stderr ("Downloading crates ...") would stop the script
# in Windows PowerShell 5.1 even with 2>$null (7/12/2026); its exit code is checked instead.
$ErrorActionPreference = "Continue"
$metaText = cargo metadata --format-version 1 --locked --manifest-path pdf-engine\Cargo.toml 2>$null
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code) { throw "cargo metadata failed with $code" }
$meta = ($metaText -join "`n") | ConvertFrom-Json
$interpret = ($meta.packages | Where-Object name -eq "hayro-interpret" | Select-Object -First 1).manifest_path | Split-Path
# The engine's last commit: the same however the branch is moved on top of others.
$commit = git log -1 --format=%H -- pdf-engine
if (git status --porcelain -- pdf-engine) { $commit += " (with uncommitted changes)" }
$bar = "=" * 78
$sb = [System.Text.StringBuilder]::new()
[void]$sb.AppendLine("EyeCanSee PDF engine ($Engine), with PDFium chromium/$Pdfium`n$bar`n")
[void]$sb.AppendLine("$Engine is part of EyeCanSee: GPL-3.0-or-later (the text is in EyeCanSee's LICENSE file).")
[void]$sb.AppendLine("Source: https://github.com/IoSonoPiero/eyecansee, folder pdf-engine/, commit $commit")
[void]$sb.AppendLine("Built by tools/build-pdf-engine-windows.ps1.`n")
[void]$sb.AppendLine("$bar`nPDFium chromium/$Pdfium (pdfium.dll), official binary of bblanchon/pdfium-binaries")
[void]$sb.AppendLine("https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F$Pdfium")
[void]$sb.AppendLine("pdfium-win-x64.tgz, SHA-256 $PdfiumSha256")
[void]$sb.AppendLine("Source of PDFium: https://pdfium.googlesource.com/pdfium/`n$bar")
[void]$sb.AppendLine("`n--- LICENSE (the build scripts of pdfium-binaries)")
[void]$sb.AppendLine((Get-Content -Raw -Encoding utf8 "$B\pdfium\LICENSE"))
foreach ($f in $pdfiumLicences) {
    [void]$sb.AppendLine("`n--- licenses/$($f.Name)")
    [void]$sb.AppendLine((Get-Content -Raw -Encoding utf8 $f.FullName))
}
[void]$sb.AppendLine("`n$bar`nICC profiles inside hayro-interpret (CC0-1.0)`n$bar")
if (-not $interpret) { throw "hayro-interpret not among the engine's crates" }
foreach ($f in "README.md", "CGATS_LICENSE.txt") {
    [void]$sb.AppendLine("`n--- assets/$f")
    [void]$sb.AppendLine((Get-Content -Raw -Encoding utf8 "$interpret\assets\$f"))
}
[void]$sb.AppendLine("")
[void]$sb.Append((Get-Content -Raw -Encoding utf8 "$B\crates.txt"))
[System.IO.File]::WriteAllText("$Out\LICENSES-PDF.txt", $sb.ToString(), [System.Text.UTF8Encoding]::new($false))

$Name = "pdf-engine-windows-x64-$Pdfium-$Build.tar.gz"
$Tgz = Join-Path $Dest $Name
if (Test-Path $Tgz) { Remove-Item $Tgz }
tar -czf $Tgz -C $Out .
if ($LASTEXITCODE -ne 0) { throw "tar failed with $LASTEXITCODE" }
# What component.rs reads back: every entry a plain file at the top ("./name"), nothing else.
$listed = tar -tzf $Tgz | Where-Object { $_ -ne "./" -and $_ -ne "." }
$deep = $listed | Where-Object { ($_ -replace '^\./', '') -match '[/\\]' }
if ($deep) { throw "entries in folders, which component::untar leaves out: $($deep -join ', ')" }
if ($listed.Count -ne 3) { throw "$($listed.Count) entries in the archive, not 3: $($listed -join ', ')" }
$hash = (Get-FileHash -Algorithm SHA256 $Tgz).Hash.ToLowerInvariant()
$size = (Get-Item $Tgz).Length
"== for src\component.rs (PDF, Windows)"
"    version: `"$Pdfium-$Build`","
"    url: `"https://github.com/IoSonoPiero/eyecansee/releases/download/components/$Name`","
"    sha256: `"$hash`","
"    size: $($size.ToString('N0', [Globalization.CultureInfo]::InvariantCulture).Replace(',', '_')),"
Remove-Item -Recurse -Force $B
