# Collects name, version, licence and licence texts of every crate linked into EyeCanSee, for the
# THIRD-PARTY-LICENSES.txt file shipped with each release. Crates without a licence file are covered
# by the standard texts from the SPDX License List, appended at the end.
# Usage: .\tools\third-party-licenses.ps1 -Project . -Out THIRD-PARTY-LICENSES.txt [-Windows]
# -Windows adds the C libraries of the Windows packages (libheif, libde265 and dav1d from vcpkg),
# with VCPKG_ROOT set (ImageMagick and its Visual C++ runtime: in the add-on since #389,
# tools\magick-component.ps1): one place for the release zip (release.yml) and the test copy (test-copy\pack-windows.ps1),
# which had the same twenty lines each (audit 7.14).
# -Program <crate> with -Project <its folder>: the same for another program of ours, the PDF engine
# (tools\build-pdf-engine-windows.ps1), without EyeCanSee's own icons.
# -MinCrates: fewer crates than this stops the script (cargo metadata gone wrong). 100 for
# EyeCanSee; the PDF engine, a much smaller program (91 crates on 7/12/2026), passes its own.
param([string]$Project, [string]$Out, [string]$Target = "x86_64-pc-windows-msvc", [string]$Features = "--no-default-features --features heif,magick,pdf,print", [switch]$Windows, [string]$Program = "eyecansee", [int]$MinCrates = 100)
Push-Location $Project
# cargo writes "Downloading crates ..." on stderr: Windows PowerShell 5.1 takes that as an error
# even with 2>$null when the caller has $ErrorActionPreference = "Stop" (build-pdf-engine-windows.ps1,
# 7/12/2026). So "Continue" only around cargo, and its exit code checked instead.
$eap = $ErrorActionPreference
$ErrorActionPreference = "Continue"
$text = cargo metadata --format-version 1 --filter-platform $Target $Features.Split(' ') 2>$null
$code = $LASTEXITCODE
$ErrorActionPreference = $eap
Pop-Location
if ($code) { throw "cargo metadata failed with $code" }
$json = ($text -join "`n") | ConvertFrom-Json
$ids = $json.resolve.nodes | ForEach-Object { $_.id }
$pkgs = $json.packages | Where-Object { $ids -contains $_.id -and $_.name -ne $Program } | Sort-Object name, version
$sb = [System.Text.StringBuilder]::new()
$shown = if ($Program -eq "eyecansee") { "EyeCanSee" } else { $Program }
[void]$sb.AppendLine("Third-party software included in $shown")
[void]$sb.AppendLine("==========================================")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("$shown is built with the following libraries. Their licences and copyright notices follow.")
[void]$sb.AppendLine("")
foreach ($p in $pkgs) { [void]$sb.AppendLine(("- {0} {1} ({2})" -f $p.name, $p.version, $p.license)) }
$missing = @()
# A crate that builds C or C++ sources of its own (a build script, and such sources outside its
# tests) puts a library inside the executable whose copyright the licence asks to repeat. Its
# licence file is in a subfolder (libjpeg-turbo, libheif, libwebp, ring); where the package has
# none, our copy of it is in tools\licenses\c\<crate>.txt (meshoptimizer, ufbx); or the crate is
# here, with the reason no notice is needed. Any other one stops the script (audit 7.7).
$cNoNotice = @{
    "libsqlite3-sys" = "SQLite is in the public domain"
    "wayland-backend" = "a small shim of the crate itself, under the crate's licence"
    "walkdir" = "its C files are comparisons never built and a shim built for DragonFly BSD only"
}
$unlisted = @()
# The standard texts appended at the end: a crate without a licence file must be covered by them.
$standard = "MIT", "Apache-2.0", "BSD-3-Clause", "BSL-1.0", "OFL-1.1", "Ubuntu-font-1.0"
$uncovered = @()
# True when the texts at the end are enough for an SPDX expression ("MIT OR Apache-2.0" needs one of
# the two, "X AND Y" or "X WITH Y" both; "/" is the old way of writing OR): each licence becomes
# $true or $false, the operators -and and -or, and nothing else reaches Invoke-Expression (audit 7.7).
function Test-Covered([string]$expr) {
    $parts = foreach ($t in (($expr -replace '([()/])', ' $1 ') -split '\s+' | Where-Object { $_ })) {
        if ($t -ceq 'AND' -or $t -ceq 'WITH') { '-and' }
        elseif ($t -ceq 'OR' -or $t -eq '/') { '-or' }
        elseif ($t -eq '(' -or $t -eq ')') { $t }
        elseif ($standard -contains $t) { '$true' }
        else { '$false' }
    }
    if (-not $parts) { return $false }
    return [bool](Invoke-Expression ($parts -join ' '))
}
foreach ($p in $pkgs) {
    $dir = Split-Path $p.manifest_path
    $files = @(Get-ChildItem -Path $dir -File) | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)' }
    # Bundled C libraries keep their licence in a subfolder (libjpeg-turbo, SQLite).
    $files = @($files) + @(Get-ChildItem -Path $dir -Recurse -File -Depth 2 -ErrorAction SilentlyContinue |
        Where-Object { $_.DirectoryName -ne $dir -and $_.Name -match '^(LICEN[CS]E|COPYING|README\.ijg)' -and $_.FullName -notmatch '\\(tests?|examples|target)\\' })
    $files = @($files | Where-Object { $_ })
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("=" * 78)
    [void]$sb.AppendLine(("{0} {1}  -  {2}" -f $p.name, $p.version, $p.license))
    if ($p.repository) { [void]$sb.AppendLine($p.repository) }
    [void]$sb.AppendLine("=" * 78)
    if ($p.authors) { [void]$sb.AppendLine("Copyright: " + ($p.authors -join ", ")) }
    $inside = @($files | Where-Object { $_.DirectoryName -ne $dir })
    $csrc = (Test-Path -LiteralPath (Join-Path $dir "build.rs")) -and @(Get-ChildItem -LiteralPath $dir -Recurse -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Extension -in '.c', '.cc', '.cpp', '.cxx' -and $_.FullName.Substring($dir.Length) -notmatch '\\(tests?|examples|benches|target)\\' }).Count -gt 0
    $notice = "$PSScriptRoot\licenses\c\$($p.name).txt"
    if ($csrc -and -not $inside -and (Test-Path -LiteralPath $notice)) {
        [void]$sb.AppendLine("")
        [void]$sb.AppendLine("--- C or C++ library inside")
        [void]$sb.AppendLine((Get-Content -Raw -Encoding utf8 -LiteralPath $notice))
    } elseif ($csrc -and -not $inside -and -not $cNoNotice.ContainsKey($p.name)) { $unlisted += "$($p.name) $($p.version)" }
    if (-not $files -and -not (Test-Covered $p.license)) { $uncovered += "$($p.name) $($p.version) ($($p.license))" }
    if (-not $files) { $missing += "$($p.name) $($p.version) ($($p.license))"; [void]$sb.AppendLine("(no licence file in the package: the full text of $($p.license) is at the end of this file)"); continue }
    foreach ($f in $files) {
        [void]$sb.AppendLine("")
        [void]$sb.AppendLine("--- " + $f.FullName.Substring($dir.Length + 1))
        [void]$sb.AppendLine((Get-Content -Raw -Encoding utf8 $f.FullName))
    }
}
# Not a crate: the icons of the buttons, inside the executable.
if ($Program -eq "eyecansee") {
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("=" * 78)
    [void]$sb.AppendLine("Lucide icons (some derived from Feather), inside eyecansee.exe  -  ISC AND MIT")
    [void]$sb.AppendLine("https://lucide.dev")
    [void]$sb.AppendLine("=" * 78)
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine((Get-Content -Raw -Encoding utf8 "$PSScriptRoot\..\assets\icons\lucide\LICENSE-lucide.txt"))
}
[void]$sb.AppendLine("")
[void]$sb.AppendLine("=" * 78)
[void]$sb.AppendLine("Standard licence texts (from the SPDX License List)")
[void]$sb.AppendLine("=" * 78)
foreach ($id in $standard) {
    $text = Get-Content -Raw -Encoding utf8 "$PSScriptRoot\licenses\$id.txt"
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("--- $id")
    [void]$sb.AppendLine($text)
}
if ($Windows) {
    $bar = "=" * 78
    # The C libraries built by vcpkg are linked into the executable: their licences and sources too.
    $sources = [ordered]@{ libheif = "https://github.com/strukturag/libheif"
                           libde265 = "https://github.com/strukturag/libde265"
                           dav1d = "https://code.videolan.org/videolan/dav1d" }
    foreach ($p in $sources.Keys) {
        $line = & "$env:VCPKG_ROOT\vcpkg.exe" list $p | Where-Object { $_ -match "^${p}:x64-windows-static\s" }
        if (-not $line) { throw "$p not installed by vcpkg in $env:VCPKG_ROOT" }
        $ver = ($line -split '\s+')[1]
        [void]$sb.AppendLine("`n$bar`n$p $ver (linked into eyecansee.exe, built with vcpkg)`nSource: $($sources[$p])`n$bar`n")
        [void]$sb.AppendLine((Get-Content -Raw -Encoding utf8 "$env:VCPKG_ROOT\installed\x64-windows-static\share\$p\copyright"))
    }
    # ImageMagick and the Microsoft C++ runtime that came with it are not in the package any more:
    # the additional formats, downloaded on request, carry their own licences
    # (tools\magick-component.ps1, #389).
}
[System.IO.File]::WriteAllText($Out, $sb.ToString(), [System.Text.UTF8Encoding]::new($false))
"crates: $($pkgs.Count)"
"without licence file: $($missing.Count)"
$missing
if ($pkgs.Count -lt $MinCrates) { throw "cargo metadata gave $($pkgs.Count) crates, fewer than $MinCrates" }
if ($uncovered) { throw "Without a licence file and with a licence whose text is not at the end (add tools\licenses\<id>.txt and its id to `$standard): $($uncovered -join ', ')" }
if ($unlisted) { throw "C or C++ inside without its copyright notice (add tools\licenses\c\<crate>.txt): $($unlisted -join ', ')" }
