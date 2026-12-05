# The additional formats for Windows (#389): the official ImageMagick build the exe is linked to
# (IM_VERSION of .github\actions\windows-deps), with the Microsoft C++ runtime it needs and its
# licences, all in one folder: component::untar keeps plain files only, no folders, so the coders
# (modules\coders) and filters (modules\filters) go next to the libraries, where magick_win points
# ImageMagick. Packed as the release "components" wants it, with its SHA-256 and size printed for
# src\component.rs (MAGICK). Nothing is uploaded.
# Use: powershell -NoProfile -ExecutionPolicy Bypass -File tools\magick-component.ps1 [-Build 1] [-NoMfc]
#   -Build: the number after ImageMagick's version (a new archive of the same version: 2, 3...).
#   -NoMfc: without mfc140u.dll, which nothing of the 0.77.0 zip imported (to try in winvm first).
# Needs IMAGE_MAGICK_DIR (an ImageMagick installed with /TASKS=install_devel).
# Output: target\magick-windows\magick-windows-x64-<version>-<build>.tar.gz
param([string]$Build = "1", [switch]$NoMfc)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Im = $env:IMAGE_MAGICK_DIR
if (-not $Im -or -not (Test-Path "$Im\CORE_RL_MagickWand_.dll")) { throw "IMAGE_MAGICK_DIR has no ImageMagick: '$Im'" }
$Ver = $env:IM_VERSION
if (-not $Ver) { $Ver = ((& "$Im\magick.exe" -version | Select-Object -First 1) -split '\s+')[2] }
$Dest = Join-Path $Root "target\magick-windows"
$Out = Join-Path $Dest "files"
if (Test-Path $Out) { Remove-Item -Recurse -Force $Out }
New-Item -ItemType Directory -Force $Out | Out-Null

# What the zip carried next to eyecansee.exe up to 0.78.0 (release.yml), flat.
$files = @(Get-ChildItem "$Im\*.dll", "$Im\*.xml", "$Im\sRGB.icc" -File) + @(Get-ChildItem "$Im\modules" -Recurse -File -Filter *.dll)
if ($NoMfc) { $files = $files | Where-Object { $_.Name -notlike 'mfc*' } }
$seen = @{}
foreach ($f in $files) {
    $key = $f.Name.ToLowerInvariant()
    # Two files of the same name would overwrite each other in one folder.
    if ($seen.ContainsKey($key)) { throw "two files named $($f.Name): $($seen[$key]) and $($f.FullName)" }
    # component::untar reads the plain 100-byte names of a tar, nothing longer.
    if ($f.Name.Length -gt 99) { throw "name too long for component::untar: $($f.Name)" }
    $seen[$key] = $f.FullName
    Copy-Item $f.FullName $Out
}
foreach ($must in "CORE_RL_MagickCore_.dll", "CORE_RL_MagickWand_.dll", "IM_MOD_RL_xcf_.dll", "IM_MOD_RL_dpx_.dll", "IM_MOD_RL_psd_.dll", "IM_MOD_RL_dng_.dll", "vcruntime140.dll") {
    if (-not (Test-Path "$Out\$must")) { throw "$must missing from the add-on" }
}

# Licences: ImageMagick's NOTICE.txt (its licence and those of the libraries it brings) and the
# runtime's terms, as THIRD-PARTY-LICENSES.txt had them up to 0.78.0.
$bar = "=" * 78
$msvc = ($files | Where-Object { $_.Name -match '^(vcruntime|msvcp|vcomp|mfc|concrt)\d' } | ForEach-Object Name | Sort-Object) -join ', '
$text = "EyeCanSee: additional formats (ImageMagick $Ver for Windows, official build)`r`n" +
    "Source: https://github.com/ImageMagick/ImageMagick`r`n$bar`r`n" +
    (Get-Content -Raw -Encoding utf8 "$Im\NOTICE.txt") +
    "`r`n$bar`r`nMicrosoft Visual C++ runtime ($msvc, from the ImageMagick Windows build)`r`n" +
    "Copyright (c) Microsoft Corporation. Redistributable files of Microsoft Visual Studio, distributed under its licence terms: https://learn.microsoft.com/visualstudio/releases/2022/redistribution`r`n"
[System.IO.File]::WriteAllText("$Out\LICENSES-ImageMagick.txt", $text, [System.Text.UTF8Encoding]::new($false))

$Name = "magick-windows-x64-$Ver-$Build.tar.gz"
$Tgz = Join-Path $Dest $Name
if (Test-Path $Tgz) { Remove-Item $Tgz }
tar -czf $Tgz -C $Out .
if ($LASTEXITCODE -ne 0) { throw "tar failed with $LASTEXITCODE" }
# What component.rs reads back: every entry a plain file at the top ("./name"), nothing else.
$listed = tar -tzf $Tgz | Where-Object { $_ -ne "./" -and $_ -ne "." }
$deep = $listed | Where-Object { ($_ -replace '^\./', '') -match '[/\\]' }
if ($deep) { throw "entries in folders, which component::untar leaves out: $($deep -join ', ')" }
if ($listed.Count -ne $seen.Count + 1) { throw "$($listed.Count) entries in the archive, $($seen.Count + 1) files" }
$hash = (Get-FileHash -Algorithm SHA256 $Tgz).Hash.ToLowerInvariant()
$size = (Get-Item $Tgz).Length
"$Name"
"files: $($seen.Count + 1), unpacked: $([math]::Round(((Get-ChildItem $Out | Measure-Object Length -Sum).Sum) / 1MB, 1)) MB"
"version: `"$Ver-$Build`""
"sha256: `"$hash`""
"size: $size"
