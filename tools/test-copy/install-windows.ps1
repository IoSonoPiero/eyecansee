# Installs the private test copy of EyeCanSee for the current user, next to the published one:
# unpacks the zip made by pack-windows.ps1 into %LOCALAPPDATA%\Programs\EyeCanSee-prova (like the
# installer of the published copy) and puts the shortcut "EyeCanSee prova" (red icon) on the
# Desktop. Run it again with a newer zip to update: the program folder is replaced, the data
# (%APPDATA%\eyecansee-prova, %LOCALAPPDATA%\eyecansee-prova) is another folder and stays.
# The shortcut starts it through avvia.ps1, which always writes the log (Piero, 21/11/2026: a crash
# during the tests must leave its trace): one file per start in %LOCALAPPDATA%\eyecansee-prova\registri,
# with the standard error (a panic of the main thread) next to it; the last 30 starts are kept.
# It also registers the copy for the current user only (HKCU), as the installer does for the
# published one (#325): "EyeCanSee prova" in Open with and in Settings > Apps > Default apps for the
# types listed in file-types.txt (from tools\eyecansee.iss, pack-windows.ps1), and "Apri con
# EyeCanSee prova" in the right-click menu of those files. Never the default: the user chooses it.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File install-windows.ps1 -Zip <zip>
#        powershell -NoProfile -ExecutionPolicy Bypass -File install-windows.ps1 -Remove
#        (-Remove takes away only what this script wrote in the registry; folder and icon stay)
param([string]$Zip, [switch]$Remove)
$ErrorActionPreference = "Stop"
$dest = Join-Path $env:LOCALAPPDATA "Programs\EyeCanSee-prova"

# The names of the registration: the test copy's own, never the published copy's (src/default_app.rs).
$name = "EyeCanSee prova"
$progs = @{ Image = "EyeCanSeeProva.Image"; Video = "EyeCanSeeProva.Video" }
$verb = "EyeCanSeeProva"
$caps = "Software\EyeCanSee prova\Capabilities"
$classes = "HKCU:\Software\Classes"

function Unregister {
    Remove-ItemProperty -Path "HKCU:\Software\RegisteredApplications" -Name $name -ErrorAction SilentlyContinue
    Remove-Item -Path "HKCU:\Software\EyeCanSee prova" -Recurse -ErrorAction SilentlyContinue
    foreach ($p in $progs.Values) { Remove-Item -LiteralPath "$classes\$p" -Recurse -ErrorAction SilentlyContinue }
    foreach ($ext in Get-ChildItem "$classes\SystemFileAssociations" -ErrorAction SilentlyContinue) {
        Remove-Item -LiteralPath (Join-Path $ext.PSPath "shell\$verb") -Recurse -ErrorAction SilentlyContinue
    }
    # The registry has no -Filter: the extensions are the keys starting with a dot.
    foreach ($ext in Get-ChildItem $classes -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName.StartsWith(".") }) {
        foreach ($p in $progs.Values) { Remove-ItemProperty -LiteralPath (Join-Path $ext.PSPath "OpenWithProgids") -Name $p -ErrorAction SilentlyContinue }
    }
}

# Sets the value $Value (the default one when $Name is "") of the key $Key, made if missing.
function Set-Value([string]$Key, [string]$Name, [string]$Value) {
    if (-not (Test-Path -LiteralPath $Key)) { New-Item -Path $Key -Force | Out-Null }
    if ($Name -eq "") { Set-Item -LiteralPath $Key -Value $Value } else { New-ItemProperty -LiteralPath $Key -Name $Name -Value $Value -PropertyType String -Force | Out-Null }
}

function Register([string]$Exe) {
    $types = Get-Content (Join-Path $dest "file-types.txt") | Where-Object { $_ -match '^[a-z0-9]+ (Image|Video)$' }
    if ($types.Count -lt 10) { throw "file-types.txt: types not found" }
    $italian = (Get-UICulture).TwoLetterISOLanguageName -eq "it"
    $open = if ($italian) { "Apri con $name" } else { "Open with $name" }
    # The exe itself, not avvia.ps1 as the desktop icon: Windows names and draws the app of a type
    # from the program of its command (through PowerShell it was "Windows PowerShell" with its
    # icon, seen on Windows 11 on 30/11). A file opened this way writes the log of Options > Diagnostics
    # only, not the standard error of avvia.ps1.
    $command = "`"$Exe`" `"%1`""
    foreach ($p in $progs.Values) {
        Set-Value "$classes\$p" "" $name
        Set-Value "$classes\$p" "FriendlyAppName" $name
        Set-Value "$classes\$p\DefaultIcon" "" "$Exe,0"
        Set-Value "$classes\$p\shell\open\command" "" $command
    }
    Set-Value "HKCU:\$caps" "ApplicationName" $name
    Set-Value "HKCU:\$caps" "ApplicationDescription" "EyeCanSee (copia di prova)"
    Set-Value "HKCU:\$caps" "ApplicationIcon" "$Exe,0"
    foreach ($t in $types) {
        $ext, $kind = $t -split ' '
        Set-Value "$classes\.$ext\OpenWithProgids" $progs[$kind] ""
        Set-Value "HKCU:\$caps\FileAssociations" ".$ext" $progs[$kind]
        Set-Value "$classes\SystemFileAssociations\.$ext\shell\$verb" "" $open
        Set-Value "$classes\SystemFileAssociations\.$ext\shell\$verb" "Icon" "$Exe,0"
        Set-Value "$classes\SystemFileAssociations\.$ext\shell\$verb\command" "" $command
    }
    Set-Value "HKCU:\Software\RegisteredApplications" $name $caps
    # Explorer reads the new types at once (SHChangeNotify SHCNE_ASSOCCHANGED), as after the installer.
    Add-Type -Namespace Ecs -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);'
    [Ecs.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
    Write-Output "Registered for $($types.Count) types: Open with, Default apps, right-click menu"
}

if ($Remove) {
    Unregister
    Write-Output "Registration of $name removed"
    exit 0
}
if (-not $Zip) { throw "-Zip <zip> or -Remove" }
# The copy installed goes only once the new one is unpacked next to it: with a wrong path or a
# broken zip it stays as it was.
if (-not (Test-Path -LiteralPath $Zip -PathType Leaf)) { throw "zip not found: $Zip" }
$new = "$dest.new"
if (Test-Path $new) { Remove-Item $new -Recurse -Force }
try {
    Expand-Archive -LiteralPath $Zip -DestinationPath $new -Force
    if (-not (Test-Path (Join-Path $new "eyecansee.exe"))) { throw "no eyecansee.exe in $Zip" }
} catch {
    if (Test-Path $new) { Remove-Item $new -Recurse -Force -ErrorAction SilentlyContinue }
    throw
}
if (Test-Path $dest) { Remove-Item $dest -Recurse -Force }
Move-Item -LiteralPath $new -Destination $dest
$exe = Join-Path $dest "eyecansee.exe"
$run = @'
$logs = Join-Path $env:LOCALAPPDATA "eyecansee-prova\registri"
New-Item -ItemType Directory -Force $logs | Out-Null
Get-ChildItem $logs -File | Where-Object { $_.Name -like "registro-*" -or $_.Name -like "stderr-*.log" } | Sort-Object LastWriteTime -Descending | Select-Object -Skip 29 | ForEach-Object { Remove-Item $_.FullName -Force }
# The diagnostic log is the program's own, switched on in Options > Diagnostics, as on Linux (Piero,
# 4/12/2026); no EYECANSEE_LOG, which would lock the switch. What the program and its libraries
# write to stderr (a crash's backtrace, mpv) still goes here.
$log = Join-Path $logs ("stderr-" + (Get-Date -Format "yyyy-MM-dd_HHmmss") + ".log")
$env:RUST_BACKTRACE = "1"
$exe = Join-Path $PSScriptRoot "eyecansee.exe"
# Each address in quotes: Start-Process joins the arguments with spaces and would split a path
# with spaces ("Open with" passes the file as one argument).
if ($args.Count -gt 0) { Start-Process -FilePath $exe -ArgumentList (($args | ForEach-Object { '"' + $_ + '"' }) -join ' ') -RedirectStandardError $log } else { Start-Process -FilePath $exe -RedirectStandardError $log }
'@
Set-Content -Path (Join-Path $dest "avvia.ps1") -Value $run -Encoding ASCII
# The icon starts avvia.ps1 through wscript with window style 0, so no console flashes (Piero,
# 9/12/2026): "-WindowStyle Hidden" hides PowerShell's window only after it has appeared.
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$vbs = 'CreateObject("WScript.Shell").Run """' + $ps + '"" -NoProfile -ExecutionPolicy Bypass -File ""' + (Join-Path $dest 'avvia.ps1') + '""", 0, False'
Set-Content -Path (Join-Path $dest "avvia.vbs") -Value $vbs -Encoding ASCII
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath("Desktop")) "EyeCanSee prova.lnk"))
$link.TargetPath = Join-Path $env:SystemRoot "System32\wscript.exe"
$link.Arguments = "`"$(Join-Path $dest 'avvia.vbs')`""
$link.WorkingDirectory = $dest
$link.IconLocation = "$exe,0"
$link.Save()
# A zip from before #325 has no list of types: nothing registered.
if (Test-Path (Join-Path $dest "file-types.txt")) {
    Unregister
    Register $exe
}
Get-Content (Join-Path $dest "BUILD.txt")
Write-Output "Installed in $dest"
