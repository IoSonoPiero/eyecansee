; Windows installer, built by .github/workflows/release.yml with Inno Setup:
;   ISCC /DAppVersion=<version> /DPkg=<folder with eyecansee.exe and the licences> tools\eyecansee.iss
; Installs for the current user (no administrator) unless "all users" is chosen at the start.
; Settings and thumbnails (%APPDATA%, %LOCALAPPDATA%) stay after uninstalling.

[Setup]
; Never change AppId: it is how Windows recognises an update of the same program.
AppId={{26C8D984-C1DA-4C83-BE57-0DACFF7F2232}
AppName=EyeCanSee
AppVersion={#AppVersion}
AppPublisher=Pierluigi Montinaro
AppComments=A viewer, manager and editor for photos, videos, 3D models and CAD drawings
AppPublisherURL=https://github.com/IoSonoPiero/eyecansee
AppSupportURL=https://github.com/IoSonoPiero/eyecansee/issues
AppUpdatesURL=https://github.com/IoSonoPiero/eyecansee/releases
DefaultDirName={autopf}\EyeCanSee
DefaultGroupName=EyeCanSee
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
SetupIconFile=..\assets\eyecansee.ico
UninstallDisplayIcon={app}\eyecansee.exe
OutputBaseFilename=EyeCanSee-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
; InfoBeforeFile: a page to read before choosing the folder (licence, no warranty, keep a backup),
; Next only, nothing to accept. Updates run the installer with /SILENT (src/update.rs), which shows
; no wizard page: it appears only when installing by hand. UTF-8 with a BOM.
Name: "en"; MessagesFile: "compiler:Default.isl"; InfoBeforeFile: "installer-info.en.txt"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"; InfoBeforeFile: "installer-info.it.txt"

[CustomMessages]
; The name of the right-click entry and the description in Default apps, in the language of the installer.
en.OpenWithEyeCanSee=Open with EyeCanSee
it.OpenWithEyeCanSee=Apri con EyeCanSee
en.AppDescription=Viewer, manager and editor for photos, videos, 3D models and CAD drawings
it.AppDescription=Visualizzatore, gestore ed editor di foto, video, modelli 3D e disegni CAD

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Pkg}\eyecansee.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Pkg}\LICENSE.txt"; DestDir: "{app}"
Source: "{#Pkg}\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"
; ImageMagick: its DLLs, configuration files and coders (modules\) next to the exe.
Source: "{#Pkg}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Pkg}\*.xml"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Pkg}\sRGB.icc"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Pkg}\modules\*"; DestDir: "{app}\modules"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\EyeCanSee"; Filename: "{app}\eyecansee.exe"
Name: "{autodesktop}\EyeCanSee"; Filename: "{app}\eyecansee.exe"; Tasks: desktopicon

[Registry]
; "Open with" for images: EyeCanSee is offered, the default program stays the user's choice.
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Image"; ValueType: string; ValueData: "EyeCanSee"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Image"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "EyeCanSee"
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Image\DefaultIcon"; ValueType: string; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Image\shell\open\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpe\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jfif\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ico\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.heic\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.heif\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hif\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.avif\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jxl\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.svg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.svgz\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tga\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.exr\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hdr\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.qoi\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pnm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pbm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pgm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ppm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.psd\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jp2\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dds\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dng\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.cr2\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.cr3\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.nef\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.arw\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.raf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.orf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.rw2\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
; 3D models (`model.rs`).
Root: HKA; Subkey: "Software\Classes\.stl\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.obj\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ply\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.glb\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.gltf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.3mf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ifc\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.fbx\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dae\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.zae\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.3ds\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.off\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.amf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wrl\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wrz\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.x3d\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.x3dv\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.x3dz\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.x3dvz\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
; Solids of mechanical CAD programs, read by the CAD engine (`occt.rs`).
Root: HKA; Subkey: "Software\Classes\.step\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.stp\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.iges\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.igs\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.brep\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.brp\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
; CAD drawings (`cad.rs`).
Root: HKA; Subkey: "Software\Classes\.dxf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dwg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.plt\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hpgl\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hpg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hgl\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
; "Open with" for videos, the same way: offered, never the default.
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Video"; ValueType: string; ValueData: "EyeCanSee"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Video"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "EyeCanSee"
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Video\DefaultIcon"; ValueType: string; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\EyeCanSee.Video\shell\open\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
; Default apps (#325): EyeCanSee registered as an application with the types it opens, so
; Settings > Apps > Default apps lists it with all of them (Microsoft, "Registering an Application
; for Use with Default Programs"). The choice of the default stays the user's: nothing here
; takes a type. HKA: per user in HKCU, for all users in HKLM, as the rest.
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "EyeCanSee"; ValueData: "Software\EyeCanSee\Capabilities"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\EyeCanSee"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "EyeCanSee"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:AppDescription}"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\eyecansee.exe,0"
; The same types and ProgIDs as "Open with" above (test in src/default_app.rs).
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpe"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jfif"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tif"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tiff"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ico"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".heic"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".heif"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hif"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avif"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jxl"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".svg"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".svgz"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tga"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".exr"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hdr"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".qoi"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pnm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pbm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pgm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ppm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".psd"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jp2"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dds"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dng"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cr2"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cr3"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".nef"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".arw"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".raf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".orf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rw2"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".stl"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".obj"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ply"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".glb"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gltf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3mf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ifc"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".fbx"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dae"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".zae"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3ds"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".off"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".amf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wrl"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wrz"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".x3d"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".x3dv"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".x3dz"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".x3dvz"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".step"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".stp"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".iges"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".igs"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".brep"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".brp"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dxf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dwg"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".plt"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hpgl"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hpg"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hgl"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "EyeCanSee.Video"
; "Open with EyeCanSee" in the right-click menu of the same types, whatever program opens them:
; SystemFileAssociations holds the verbs of an extension that do not depend on its default
; program. In the classic menu (Windows 10, and Show more options on Windows 11): the new menu of
; Windows 11 shows only commands of packaged extensions (IExplorerCommand), not these verbs.
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpe\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpe\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpe\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jfif\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gif\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ico\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.heic\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.heic\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.heic\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.heif\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.heif\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.heif\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hif\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hif\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hif\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avif\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jxl\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svgz\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svgz\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.svgz\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tga\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.exr\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hdr\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qoi\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pnm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pbm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ppm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psd\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jp2\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dds\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dng\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr2\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cr3\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nef\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.arw\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.orf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rw2\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.stl\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.stl\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.stl\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.obj\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.obj\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.obj\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ply\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ply\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ply\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.glb\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.glb\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.glb\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gltf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gltf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.gltf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3mf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3mf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3mf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ifc\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ifc\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ifc\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fbx\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fbx\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fbx\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dae\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dae\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dae\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zae\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zae\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.zae\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3ds\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3ds\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3ds\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.off\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.off\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.off\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.amf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.amf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.amf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wrl\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wrl\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wrl\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wrz\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wrz\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wrz\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3d\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3d\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3d\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dv\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dv\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dv\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dz\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dz\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dz\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dvz\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dvz\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3dvz\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.step\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.step\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.step\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.stp\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.stp\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.stp\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.iges\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.iges\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.iges\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.igs\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.igs\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.igs\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.brep\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.brep\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.brep\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.brp\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.brp\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.brp\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dxf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dxf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dxf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dwg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dwg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dwg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.plt\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.plt\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.plt\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hpgl\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hpgl\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hpgl\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hpg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hpg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hpg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hgl\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hgl\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.hgl\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mkv\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mkv\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mkv\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avi\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avi\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.avi\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
; Explorer keeps the name of every program it has seen (MuiCache) and never reads it again: copies
; installed before the exe was named "EyeCanSee" showed "eyecansee" in "Open with" even after
; updating. Removed at every install and update; Windows takes the name from the exe again.
Root: HKCU; Subkey: "Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache"; ValueType: none; ValueName: "{app}\eyecansee.exe.FriendlyAppName"; Flags: deletevalue

[UninstallDelete]
; Components the app downloaded on request (the video engine): gone with the program. Settings
; (%APPDATA%\EyeCanSee) and the thumbnail cache (%LOCALAPPDATA%\EyeCanSee\thumbs.db) stay.
Type: filesandordirs; Name: "{localappdata}\EyeCanSee\components"

[Run]
Filename: "{app}\eyecansee.exe"; Description: "{cm:LaunchProgram,EyeCanSee}"; Flags: nowait postinstall skipifsilent

[Code]
// #210: the desktop icons made by Tools > Create desktop icon ("EyeCanSee", "EyeCanSee (2)"...)
// go with the program when they start the eyecansee.exe being removed. [UninstallDelete] deletes
// by name only, so the target of each shortcut is read first: one to another copy stays.
// [Unverified] Not built or run yet: to be tried in the Windows VM.
procedure RemoveOwnIcons(Dir: String);
var
  Find: TFindRec;
  Shell, Link: Variant;
  Exe, Target: String;
begin
  Exe := Lowercase(ExpandConstant('{app}\eyecansee.exe'));
  if FindFirst(Dir + '\EyeCanSee*.lnk', Find) then
  try
    Shell := CreateOleObject('WScript.Shell');
    repeat
      Link := Shell.CreateShortcut(Dir + '\' + Find.Name);
      Target := Link.TargetPath;
      if Lowercase(Target) = Exe then
        DeleteFile(Dir + '\' + Find.Name);
    until not FindNext(Find);
  finally
    FindClose(Find);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    RemoveOwnIcons(ExpandConstant('{userdesktop}'));
    // The public desktop only when installed for all users: it needs the rights it had.
    if IsAdminInstallMode then
      RemoveOwnIcons(ExpandConstant('{commondesktop}'));
  end;
end;
