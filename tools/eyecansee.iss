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

[InstallDelete]
; ImageMagick came next to the exe up to 0.78.0; from 0.79.0 it is an add-on downloaded on request
; into the components' folder (#389). An update over an older installation removes what it left:
; its libraries, coders (modules\), settings and the Microsoft runtime that came with it. Only
; these names: nothing else of the folder. Only where EyeCanSee's exe already is (OwnFolder, audit
; 6/12 C.7): chosen by mistake, a folder of other programs keeps its modules\ and its runtime.
Type: filesandordirs; Name: "{app}\modules"; Check: OwnFolder
Type: files; Name: "{app}\CORE_RL_*.dll"; Check: OwnFolder
Type: files; Name: "{app}\mfc140u.dll"; Check: OwnFolder
Type: files; Name: "{app}\msvcp140*.dll"; Check: OwnFolder
Type: files; Name: "{app}\vcomp140.dll"; Check: OwnFolder
Type: files; Name: "{app}\vcruntime140*.dll"; Check: OwnFolder
Type: files; Name: "{app}\sRGB.icc"; Check: OwnFolder
Type: files; Name: "{app}\colors.xml"; Check: OwnFolder
Type: files; Name: "{app}\configure.xml"; Check: OwnFolder
Type: files; Name: "{app}\delegates.xml"; Check: OwnFolder
Type: files; Name: "{app}\english.xml"; Check: OwnFolder
Type: files; Name: "{app}\locale.xml"; Check: OwnFolder
Type: files; Name: "{app}\log.xml"; Check: OwnFolder
Type: files; Name: "{app}\mime.xml"; Check: OwnFolder
Type: files; Name: "{app}\policy.xml"; Check: OwnFolder
Type: files; Name: "{app}\thresholds.xml"; Check: OwnFolder
Type: files; Name: "{app}\type-ghostscript.xml"; Check: OwnFolder
Type: files; Name: "{app}\type.xml"; Check: OwnFolder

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
; The rarer formats (`decode.rs`) and camera RAW files (rawler); every format is in a test (`default_app.rs`).
Root: HKA; Subkey: "Software\Classes\.apng\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.cur\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpo\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jps\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pam\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ff\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ora\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pcx\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.sgi\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.rgb\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.rgba\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.bw\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wbmp\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.xbm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.xpm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.otb\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.icns\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.j2k\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.j2c\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpx\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.psb\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.xcf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ras\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.sun\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pict\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pct\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.miff\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mng\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jng\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dpx\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.cin\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.fits\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pfm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pgx\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wpg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.viff\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.vicar\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.3fr\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ari\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.crm\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.crw\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dcr\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.dcs\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.erf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.fff\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.iiq\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.kdc\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mef\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mos\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mrw\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.nrw\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ori\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pef\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.qtk\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.raw\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.rwl\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.sr2\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.srf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.srw\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.x3f\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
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
Root: HKA; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.lrv\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.insv\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.mts\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.3gp\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.ogv\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Video"; ValueData: ""; Flags: uninsdeletevalue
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
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".apng"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cur"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpo"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jps"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pam"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ff"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ora"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pcx"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".sgi"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rgb"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rgba"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bw"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wbmp"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xbm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xpm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".otb"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".icns"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".j2k"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".j2c"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpx"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".psb"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xcf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ras"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".sun"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pict"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pct"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".miff"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mng"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jng"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dpx"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".cin"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".fits"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pfm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pgx"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wpg"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".viff"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".vicar"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3fr"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ari"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".crm"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".crw"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dcr"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dcs"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".erf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".fff"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".iiq"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".kdc"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mef"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mos"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mrw"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".nrw"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ori"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pef"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".qtk"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".raw"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rwl"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".sr2"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".srf"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".srw"; ValueData: "EyeCanSee.Image"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".x3f"; ValueData: "EyeCanSee.Image"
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
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".lrv"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".insv"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mts"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3gp"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "EyeCanSee.Video"
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogv"; ValueData: "EyeCanSee.Video"
; "Open with EyeCanSee" in the right-click menu of the same types, whatever program opens them:
; SystemFileAssociations holds the verbs of an extension that do not depend on its default
; program. In the classic menu (Show more options on Windows 11): the new menu of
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
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.apng\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.apng\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.apng\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cur\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cur\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cur\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpo\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpo\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpo\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jps\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jps\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jps\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pam\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pam\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pam\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ff\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ff\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ff\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ora\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ora\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ora\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pcx\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sgi\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sgi\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sgi\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rgb\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rgb\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rgb\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rgba\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rgba\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rgba\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bw\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bw\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.bw\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wbmp\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wbmp\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wbmp\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xbm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xbm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xbm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xpm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xpm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xpm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.otb\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.otb\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.otb\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.icns\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.icns\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.icns\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2k\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.j2c\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpx\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpx\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpx\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psb\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psb\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.psb\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xcf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xcf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.xcf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ras\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ras\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ras\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sun\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sun\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sun\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pict\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pict\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pict\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pct\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pct\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pct\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.miff\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.miff\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.miff\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mng\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mng\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mng\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jng\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jng\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jng\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dpx\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dpx\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dpx\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cin\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cin\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.cin\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fits\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fits\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fits\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pfm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pfm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pfm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgx\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgx\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pgx\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wpg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wpg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wpg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.viff\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.viff\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.viff\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.vicar\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.vicar\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.vicar\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3fr\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ari\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ari\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ari\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.crm\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.crm\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.crm\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.crw\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.crw\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.crw\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcr\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcs\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcs\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.dcs\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.erf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fff\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fff\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.fff\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.iiq\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.iiq\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.iiq\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.kdc\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mef\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mef\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mef\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mos\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mos\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mos\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mrw\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.nrw\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ori\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ori\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ori\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pef\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qtk\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qtk\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.qtk\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raw\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raw\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.raw\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rwl\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rwl\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.rwl\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.sr2\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.srw\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.x3f\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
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
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4v\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4v\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m4v\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.lrv\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.lrv\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.lrv\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.insv\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.insv\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.insv\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wmv\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wmv\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.wmv\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpeg\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpeg\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mpeg\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mts\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mts\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.mts\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m2ts\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m2ts\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.m2ts\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3gp\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3gp\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.3gp\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flv\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flv\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.flv\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogv\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogv\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.ogv\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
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
// [InstallDelete] only in a folder that holds EyeCanSee already (an update, or 0.78.0's zip
// unpacked there), checked before the new exe arrives (audit 6/12 C.7).
function OwnFolder: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\eyecansee.exe'));
end;

// #210: the desktop icons made by Tools > Create desktop icon ("EyeCanSee", "EyeCanSee (2)"...)
// go with the program when they start the eyecansee.exe being removed. [UninstallDelete] deletes
// by name only, so the target of each shortcut is read first: one to another copy stays.
// Tried in the Windows VM on 22/11/2026, installed for the current user: the icon made by the
// menu went, one to another program stayed. Not tried: the public desktop (all users).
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

// Audit 6/12 S.2: installed for all users in a folder outside Program Files (DC1), the program
// folder took the permissions of the folder above it (C:\ lets every user change what is made in
// it). It gets those of Program Files: administrators and the system change it, the users read
// and run it. Only a folder made by this installation or already holding EyeCanSee: a folder of
// other programs, chosen by mistake, is left as it is. Program Files has them already.
var
  LockFolder: Boolean;

function UnderProgramFiles(Dir: String): Boolean;
begin
  Dir := Lowercase(AddBackslash(Dir));
  Result := (Pos(Lowercase(AddBackslash(ExpandConstant('{commonpf64}'))), Dir) = 1) or
    (Pos(Lowercase(AddBackslash(ExpandConstant('{commonpf32}'))), Dir) = 1);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  App: String;
  Code: Integer;
begin
  App := ExpandConstant('{app}');
  // ssInstall: before [InstallDelete] and the files, so the folder is still as it was found.
  if CurStep = ssInstall then
    LockFolder := IsAdminInstallMode and not UnderProgramFiles(App) and
      (not DirExists(App) or FileExists(App + '\eyecansee.exe'))
  else if (CurStep = ssPostInstall) and LockFolder then
  begin
    // Administrators (S-1-5-32-544) and SYSTEM (S-1-5-18) full control, Users (S-1-5-32-545)
    // read and run, inherited by everything in the folder; nothing from the folder above.
    if not Exec(ExpandConstant('{sys}\icacls.exe'), '"' + App + '" /inheritance:r /grant:r *S-1-5-32-544:(OI)(CI)F *S-1-5-18:(OI)(CI)F *S-1-5-32-545:(OI)(CI)RX', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      Log('icacls on ' + App + ' failed: ' + IntToStr(Code));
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
