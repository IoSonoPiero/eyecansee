; Windows installer, built by .github/workflows/release.yml with Inno Setup:
;   ISCC /DAppVersion=<version> /DPkg=<folder with eyecansee.exe and the licences> tools\eyecansee.iss
; Installs for the current user (no administrator) unless "all users" is chosen at the start.
; Settings and thumbnails (%APPDATA%, %LOCALAPPDATA%) stay after uninstalling; the profile of the
; PDF engine's box goes (CurUninstallStepChanged).

[Setup]
; Never change AppId: it is how Windows recognises an update of the same program.
AppId={{26C8D984-C1DA-4C83-BE57-0DACFF7F2232}
AppName=EyeCanSee
AppVersion={#AppVersion}
; In the properties of the installer's own file (without it, version 0.0.0.0). Numbers and dots only,
; as VERSION is. The company, the description and the product version follow from the lines around.
VersionInfoVersion={#AppVersion}
VersionInfoProductName=EyeCanSee
AppPublisher=Pierluigi Montinaro
AppComments=A multimedia manager for Linux and Windows. One place to manage your photos, videos, 3D models, CAD drawings and PDFs, wherever they are.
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
en.AppDescription=One place to manage your photos, videos, 3D models, CAD drawings and PDFs, wherever they are.
it.AppDescription=Un posto solo per gestire foto, video, modelli 3D, disegni CAD e PDF, ovunque siano.
; PrepareToInstall, and NextButtonClick for the last two: %1 the folder chosen.
en.FolderIsALink=The folder %1 is a link to another folder. To install EyeCanSee for all users, run Setup again and choose a folder that is not a link.
it.FolderIsALink=La cartella %1 è un collegamento a un'altra cartella. Per installare EyeCanSee per tutti gli utenti, riavvia l'installazione e scegli una cartella che non sia un collegamento.
en.FolderNotEmpty=The folder %1 already has other files in it. To install EyeCanSee for all users, choose an empty folder or a new one.
it.FolderNotEmpty=Nella cartella %1 ci sono già altri file. Per installare EyeCanSee per tutti gli utenti, scegli una cartella vuota o una nuova.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Dirs]
; Before any file is copied: the rights of EyeCanSee's own folder (R19.1, SecureFolder).
Name: "{app}"; Check: OwnToSecure; AfterInstall: SecureFolder

[Files]
Source: "{#Pkg}\eyecansee.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Pkg}\LICENSE.txt"; DestDir: "{app}"
Source: "{#Pkg}\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"

[InstallDelete]
; ImageMagick came next to the exe from 0.27.0 to 0.78.0; from 0.79.0 it is an add-on downloaded on
; request into the components' folder (#389). An update over an installation of those versions
; removes what their installer put there: its libraries, coders and filters (modules\), settings and
; the Microsoft runtime that came with it. Only these names, and only where one of those installers
; installed EyeCanSee (OldMagick, IN1): never in a folder of other programs, not even at an update
; (eyecansee.exe there proves nothing), and in modules\ only ImageMagick's own files.
Type: files; Name: "{app}\modules\coders\IM_MOD_RL_*.dll"; Check: OldMagick
Type: files; Name: "{app}\modules\filters\FILTER_*.dll"; Check: OldMagick
Type: dirifempty; Name: "{app}\modules\coders"; Check: OldMagick
Type: dirifempty; Name: "{app}\modules\filters"; Check: OldMagick
Type: dirifempty; Name: "{app}\modules"; Check: OldMagick
Type: files; Name: "{app}\CORE_RL_*.dll"; Check: OldMagick
Type: files; Name: "{app}\mfc140u.dll"; Check: OldMagick
Type: files; Name: "{app}\msvcp140*.dll"; Check: OldMagick
Type: files; Name: "{app}\vcomp140.dll"; Check: OldMagick
Type: files; Name: "{app}\vcruntime140*.dll"; Check: OldMagick
Type: files; Name: "{app}\sRGB.icc"; Check: OldMagick
Type: files; Name: "{app}\colors.xml"; Check: OldMagick
Type: files; Name: "{app}\configure.xml"; Check: OldMagick
Type: files; Name: "{app}\delegates.xml"; Check: OldMagick
Type: files; Name: "{app}\english.xml"; Check: OldMagick
Type: files; Name: "{app}\locale.xml"; Check: OldMagick
Type: files; Name: "{app}\log.xml"; Check: OldMagick
Type: files; Name: "{app}\mime.xml"; Check: OldMagick
Type: files; Name: "{app}\policy.xml"; Check: OldMagick
Type: files; Name: "{app}\thresholds.xml"; Check: OldMagick
Type: files; Name: "{app}\type-ghostscript.xml"; Check: OldMagick
Type: files; Name: "{app}\type.xml"; Check: OldMagick

[Icons]
Name: "{autoprograms}\EyeCanSee"; Filename: "{app}\eyecansee.exe"
Name: "{autodesktop}\EyeCanSee"; Filename: "{app}\eyecansee.exe"; Tasks: desktopicon; Check: NewDesktopIcon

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
; PDF documents (Piero, 12/12/2026): offered, as the rest, and never taken (test in src/default_app.rs).
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "EyeCanSee.Image"; ValueData: ""; Flags: uninsdeletevalue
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
Root: HKA; Subkey: "Software\EyeCanSee\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "EyeCanSee.Image"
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
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\EyeCanSee"; ValueType: string; ValueData: "{cm:OpenWithEyeCanSee}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\EyeCanSee"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\eyecansee.exe,0"
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\EyeCanSee\command"; ValueType: string; ValueData: """{app}\eyecansee.exe"" ""%1"""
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
; (%APPDATA%\EyeCanSee) and the thumbnail cache (%LOCALAPPDATA%\EyeCanSee\thumbs.db) stay. Those of
; the user who uninstalls: the profiles of the other users of the computer are not touched. Not those
; that another copy of EyeCanSee uses (SetComponentsAside).
Type: filesandordirs; Name: "{localappdata}\EyeCanSee\components"

[Run]
Filename: "{app}\eyecansee.exe"; Description: "{cm:LaunchProgram,EyeCanSee}"; Flags: nowait postinstall skipifsilent

[Code]
// IN1 (Piero, 7/12/2026): the installer touches only what is EyeCanSee's, at the first
// installation and at every update. eyecansee.exe in the folder proves nothing: from the second
// installation on, a folder of other programs holds it too (audit 6/12 C.7 and S.2 protected such
// a folder only the first time; seen in the Windows VM on 7/12). Decided at ssInstall, before
// [InstallDelete] and the files, while the folder and the uninstall key are as they were found:
// - OldMagickHere: an installer of 0.27.0-0.78.x, which put ImageMagick next to the exe, installed
//   EyeCanSee in this very folder (its uninstall key says so); only then [InstallDelete] runs;
// - Own: the folder is EyeCanSee's own (FolderIsOurs), recorded in the uninstall key for updates.
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#SetupSetting("AppId")}_is1';
  // What EyeCanSee's installers put in its folder, and ImageMagick's part up to 0.78.x (the same
  // names as [InstallDelete]; src/old_magick.rs checks them).
  OurNames = 'eyecansee.exe|LICENSE.txt|THIRD-PARTY-LICENSES.txt|unins000.exe|unins000.dat|unins000.msg';
  MagickNames = 'CORE_RL_*.dll|mfc140u.dll|msvcp140*.dll|vcomp140.dll|vcruntime140*.dll|sRGB.icc|colors.xml|configure.xml|delegates.xml|english.xml|locale.xml|log.xml|mime.xml|policy.xml|thresholds.xml|type-ghostscript.xml|type.xml|modules';

var
  OldMagickHere, Own, SetRights, Cleared, HadDesktopIcon, BoxCleared, WasHere: Boolean;
  // The types registered, with their dot: read by the uninstaller before their key goes.
  Types: TArrayOfString;
  // Where the uninstaller keeps the components another copy uses ('': none does).
  Aside: String;

// Check of [InstallDelete].
function OldMagick: Boolean;
begin
  Result := OldMagickHere;
end;

// The version that an installation of EyeCanSee in Dir wrote in its uninstall key under Root
// (HKLM for all users, HKCU for one); '' if there is none or it names another folder.
function InstalledVersionIn(Root: Integer; Dir: String): String;
var
  Key, Path, Version: String;
begin
  Result := '';
  Key := ExpandConstant(UninstallKey);
  if RegQueryStringValue(Root, Key, 'Inno Setup: App Path', Path) and
    (CompareText(RemoveBackslashUnlessRoot(Path), RemoveBackslashUnlessRoot(Dir)) = 0) and
    RegQueryStringValue(Root, Key, 'DisplayVersion', Version) then
    Result := Version;
end;

// Whether Version ('0.78.0') is one whose installer put ImageMagick next to the exe (#389).
function CarriedMagick(Version: String): Boolean;
var
  Dot, Minor: Integer;
begin
  Result := False;
  if Copy(Version, 1, 2) <> '0.' then
    Exit;
  Delete(Version, 1, 2);
  Dot := Pos('.', Version);
  if Dot > 0 then
  begin
    Minor := StrToIntDef(Copy(Version, 1, Dot - 1), -1);
    Result := (Minor >= 27) and (Minor <= 78);
  end;
end;

// How many files and folders of Dir match Pattern.
function CountIn(Dir, Pattern: String): Integer;
var
  Find: TFindRec;
begin
  Result := 0;
  if FindFirst(Dir + '\' + Pattern, Find) then
  try
    repeat
      if (Find.Name <> '.') and (Find.Name <> '..') then
        Result := Result + 1;
    until not FindNext(Find);
  finally
    FindClose(Find);
  end;
end;

// Whether everything in Dir matches one of Patterns ('|' between them); a folder not there holds
// nothing.
function HoldsOnly(Dir, Patterns: String): Boolean;
var
  Bar, Matched: Integer;
begin
  Matched := 0;
  while Patterns <> '' do
  begin
    Bar := Pos('|', Patterns);
    if Bar = 0 then
      Bar := Length(Patterns) + 1;
    Matched := Matched + CountIn(Dir, Copy(Patterns, 1, Bar - 1));
    Delete(Patterns, 1, Bar);
  end;
  Result := Matched = CountIn(Dir, '*');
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
    // Without Windows Script Host (some companies turn it off) the icon stays and the uninstallation
    // goes on: no error message for an icon (audit 30/12 N57.d1).
    try
      Shell := CreateOleObject('WScript.Shell');
      repeat
        Link := Shell.CreateShortcut(Dir + '\' + Find.Name);
        Target := Link.TargetPath;
        if Lowercase(Target) = Exe then
          DeleteFile(Dir + '\' + Find.Name);
      until not FindNext(Find);
    except
      Log('RemoveOwnIcons: ' + GetExceptionMessage);
    end;
  finally
    FindClose(Find);
  end;
end;

// Audit 6/12 S.2 and IN1: installed for all users in a folder outside Program Files (DC1), the
// program folder took the permissions of the folder above it (C:\ lets every user change what is
// made in it). A folder of EyeCanSee's own gets those of Program Files, at every installation; in
// a folder of other programs, chosen by mistake, only EyeCanSee's files get them, and the folder
// and the rest stay as they were. Program Files has them already.
function UnderProgramFiles(Dir: String): Boolean;
begin
  Dir := Lowercase(AddBackslash(Dir));
  Result := (Pos(Lowercase(AddBackslash(ExpandConstant('{commonpf64}'))), Dir) = 1) or
    (Pos(Lowercase(AddBackslash(ExpandConstant('{commonpf32}'))), Dir) = 1);
end;

// Whether App is EyeCanSee's own folder, whose rights the installer may set:
// - as the installation of EyeCanSee in it recorded (OwnFolder, from 0.79.0 on);
// - a folder not there yet, made by this installation;
// - after an older installer of EyeCanSee in it, which recorded nothing (0.78.0 and before): only
//   if it holds nothing but what those installers put there;
// - a folder already there but empty (made beforehand, by hand or with "Make New Folder"): nothing
//   of other programs is in it, and left as it is anyone could write in it.
// A folder found with anything else in it is not: one of other programs, where an EyeCanSee of 0.80.0 or
// before, or one for the current user, was installed (for all users, no new one is: HasOtherFiles).
function FolderIsOurs(App: String): Boolean;
var
  Root: Integer;
  Recorded, Names: String;
begin
  Root := HKCU;
  if IsAdminInstallMode then
    Root := HKLM;
  Recorded := '';
  if InstalledVersionIn(Root, App) <> '' then
    Recorded := GetPreviousData('OwnFolder', '');
  if Recorded <> '' then
    Result := Recorded = '1'
  else if not DirExists(App) then
    Result := True
  else if (InstalledVersionIn(HKLM, App) <> '') or (InstalledVersionIn(HKCU, App) <> '') then
  begin
    Names := OurNames;
    if OldMagickHere then
      Names := Names + '|' + MagickNames;
    Result := HoldsOnly(App, Names) and HoldsOnly(App + '\modules', 'coders|filters') and
      HoldsOnly(App + '\modules\coders', 'IM_MOD_RL_*.dll') and HoldsOnly(App + '\modules\filters', 'FILTER_*.dll');
  end
  else if CountIn(App, '*') = 0 then
    Result := True
  else
    Result := False;
end;

// ISCALT (D602, Piero, 31/12/2026): whether EyeCanSee must not be installed for all users in App, where
// there are files already, of other programs or of a user: Windows could load their libraries into
// EyeCanSee. Never where EyeCanSee is installed already (its uninstall key says so), whatever else is
// there: an update goes on. Under Program Files, where only administrators write, EyeCanSee's own files
// are no reason either: a copy of the zip, or the libraries set aside (SetLibrariesAside) and left behind.
function HasOtherFiles(App: String): Boolean;
begin
  Result := IsAdminInstallMode and (CountIn(App, '*') > 0) and
    (InstalledVersionIn(HKLM, App) = '') and (InstalledVersionIn(HKCU, App) = '') and
    not (UnderProgramFiles(App) and HoldsOnly(App, OurNames + '|*.old'));
end;

// icacls on Target alone, never /T: a folder that another user made may hold a link to a folder
// elsewhere, and what is behind it is not EyeCanSee's. Whether it managed; if not, in the log.
function Icacls(Target, Args: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\icacls.exe'), '"' + Target + '" ' + Args, '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
  if not Result then
    Log('icacls ' + Args + ' on ' + Target + ' failed: ' + IntToStr(Code));
end;

// Administrators (S-1-5-32-544) the owner of Target: the owner can always give the rights back to
// everyone (Windows 11, 8/12).
function AdminsOwn(Target: String): Boolean;
begin
  Result := Icacls(Target, '/setowner *S-1-5-32-544');
end;

// The rights of Program Files on Target: administrators (S-1-5-32-544) and SYSTEM (S-1-5-18) full
// control, users (S-1-5-32-545) read and run, nothing from the folder above. Flags '(OI)(CI)' for
// a folder: everything in it gets them too. The rights given by hand stay: see Cleared.
procedure Restrict(Target, Flags: String);
begin
  Icacls(Target, '/inheritance:r /grant:r *S-1-5-32-544:' + Flags + 'F *S-1-5-18:' + Flags + 'F *S-1-5-32-545:' + Flags + 'RX');
end;

// Whether an installation before this one took away the rights given by hand on App, EyeCanSee's own
// folder (/reset). Done once: from /reset until Restrict the folder has the rights of the one above,
// which may let everyone write in it.
function WasCleared(App: String): Boolean;
var
  Value: String;
begin
  Result := (InstalledVersionIn(HKLM, App) <> '') and
    RegQueryStringValue(HKLM, ExpandConstant(UninstallKey), 'EyeCanSee: Cleared', Value) and (Value = '1');
end;

// Check of [Dirs].
function OwnToSecure: Boolean;
begin
  Result := SetRights and Own;
end;

// The rights of EyeCanSee's own folder, as soon as it is there and before its files: given after them,
// whoever could write in it changed eyecansee.exe meanwhile, or kept it open for writing (R19.1).
procedure SecureFolder;
var
  App: String;
  Owned: Boolean;
begin
  App := ExpandConstant('{app}');
  // A folder made beforehand by a user is that user's, empty or with an EyeCanSee of 0.78.x or
  // 0.79.0 in it, which did not change its owner (audit 0.80.0 N57.1): administrators own it first.
  Owned := AdminsOwn(App);
  if Owned and not Cleared then
    Cleared := Icacls(App, '/reset');
  Restrict(App, '(OI)(CI)');
end;

// Libraries next to eyecansee.exe, in EyeCanSee's own folder where it was installed for all users
// already: EyeCanSee puts none there (ImageMagick's of 0.78.x are gone by now, [InstallDelete]), so another
// user left them before the folder had its rights, and Windows would load them into EyeCanSee, whoever
// opens it. Renamed, not deleted.
procedure SetLibrariesAside(App: String);
var
  Find: TFindRec;
  Aside: String;
begin
  if FindFirst(App + '\*.dll', Find) then
  try
    repeat
      if (Find.Attributes and FILE_ATTRIBUTE_DIRECTORY) = 0 then
      begin
        Aside := App + '\' + Find.Name + '.old';
        while FileExists(Aside) or DirExists(Aside) do
          Aside := Aside + '.old';
        if RenameFile(App + '\' + Find.Name, Aside) then
          Log(Find.Name + ' is not of EyeCanSee: now ' + Aside)
        else
          Log(Find.Name + ' is not of EyeCanSee, and was not renamed');
      end;
    until not FindNext(Find);
  finally
    FindClose(Find);
  end;
end;

// One of EyeCanSee's files. In its own folder it takes the folder's rights, already set, and only
// those; in a folder of other programs it gets rights of its own.
procedure SecureFile(Name: String; InOwnFolder: Boolean);
begin
  if not FileExists(Name) then
    Exit;
  AdminsOwn(Name);
  if InOwnFolder then
    Icacls(Name, '/reset')
  else
    Restrict(Name, '');
end;

// EyeCanSee's files: the exe, the licences, the uninstaller and its log (which the uninstaller, run
// as administrator, trusts). Each update writes them anew.
procedure SecureOurFiles(App: String; InOwnFolder: Boolean);
var
  Uninst: String;
begin
  SecureFile(App + '\eyecansee.exe', InOwnFolder);
  SecureFile(App + '\LICENSE.txt', InOwnFolder);
  SecureFile(App + '\THIRD-PARTY-LICENSES.txt', InOwnFolder);
  Uninst := ExpandConstant('{uninstallexe}');
  SecureFile(Uninst, InOwnFolder);
  SecureFile(ChangeFileExt(Uninst, '.dat'), InOwnFolder);
  SecureFile(ChangeFileExt(Uninst, '.msg'), InOwnFolder);
end;

// Check of the desktop icon: not made again by an update, or one deleted by the user came back every
// time (audit 0.80.0 N57.2). Made the first time, or when its box is ticked for the first time now.
function NewDesktopIcon: Boolean;
begin
  Result := BoxCleared or not HadDesktopIcon;
end;

// Whether the installation of EyeCanSee already in App, for the same users, chose the desktop icon:
// the boxes ticked then, as Inno Setup keeps them in the uninstall key.
function ChoseDesktopIcon(App: String): Boolean;
var
  Root: Integer;
  Tasks: String;
begin
  Root := HKCU;
  if IsAdminInstallMode then
    Root := HKLM;
  Result := (InstalledVersionIn(Root, App) <> '') and
    RegQueryStringValue(Root, ExpandConstant(UninstallKey), 'Inno Setup: Selected Tasks', Tasks) and
    (Pos('desktopicon', Tasks) > 0);
end;

// Installed again by hand, the icon chosen then and deleted since: its box comes up ticked, as Inno
// Setup remembers it, and would do nothing. Without its tick, the first time the page is shown; ticked
// again, the icon is made (NewDesktopIcon).
procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpSelectTasks) and not WizardSilent and not BoxCleared and
    ChoseDesktopIcon(ExpandConstant('{app}')) and
    not FileExists(ExpandConstant('{autodesktop}\EyeCanSee.lnk')) then
  begin
    BoxCleared := True;
    WizardSelectTasks('!desktopicon');
  end;
end;

// Another folder asked for where it is chosen (HasOtherFiles); silent, in PrepareToInstall.
function NextButtonClick(CurPageID: Integer): Boolean;
var
  App: String;
begin
  Result := True;
  App := RemoveBackslashUnlessRoot(WizardDirValue);
  if (CurPageID = wpSelectDir) and not WizardSilent and HasOtherFiles(App) then
  begin
    MsgBox(FmtMessage(CustomMessage('FolderNotEmpty'), [App]), mbError, MB_OK);
    Result := False;
  end;
end;

// Installed over an open EyeCanSee, nothing was installed: CloseApplications did not manage to close
// it (exit code 5; Windows 11, 21/12). The installer asks to close it, as the uninstaller does (CloseFirst),
// with Inno Setup's own words: closed by the user, EyeCanSee asks about its jobs and changes. Seen
// from eyecansee.exe in use, not from the mutex: also versions before 0.80.0, which make none, and
// one open in another user's session; the zip, Scoop's and the test copy run from other folders.
function OpenForWriting(Name: String; Access, Share, Security, Disposition, Flags: Cardinal; Template: THandle): THandle;
  external 'CreateFileW@kernel32.dll stdcall setuponly';
function CloseOpened(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall setuponly';

// Windows refuses to open for writing the exe of a program that runs: ERROR_SHARING_VIOLATION (32).
// Any other refusal (not there, no rights) is not this one's to tell.
function InUse(FileName: String): Boolean;
var
  Handle: THandle;
begin
  Result := False;
  // GENERIC_WRITE, shared with everyone, OPEN_EXISTING.
  Handle := OpenForWriting(FileName, $40000000, 7, 0, 3, 0, 0);
  if Handle = $FFFFFFFF then
    Result := DLLGetLastError = 32
  else
    CloseOpened(Handle);
end;

// Whether it still is after Tenths of a second: asked again until then, as the exe can stay in use
// for a moment after EyeCanSee has closed.
function StillInUse(FileName: String; Tenths: Integer): Boolean;
begin
  Result := InUse(FileName);
  while Result and (Tenths > 0) do
  begin
    Sleep(100);
    Tenths := Tenths - 1;
    Result := InUse(FileName);
  end;
end;

function FileAttributes(Name: String): Cardinal;
  external 'GetFileAttributesW@kernel32.dll stdcall setuponly';

// Whether Dir is there and is a link (a junction, a symbolic link), whatever it leads to.
function IsLink(Dir: String): Boolean;
var
  Attributes: Cardinal;
begin
  Attributes := FileAttributes(Dir);
  // INVALID_FILE_ATTRIBUTES (not there); FILE_ATTRIBUTE_REPARSE_POINT.
  Result := (Attributes <> $FFFFFFFF) and ((Attributes and $400) <> 0);
end;

// First, for all users outside Program Files: a folder that is a link is refused. It stays of the user who
// made it, who can lead it elsewhere afterwards: icacls and the files go to where it leads, and the program
// opened from it by everyone would be another. Silent, the reason is said here, once.
//
// Then a folder with files already in it (HasOtherFiles): silent, no window of ours, the reason in the log.
//
// Before anything is touched. Cancel, or the message suppressed (winget, Chocolatey, the updates of
// 0.79.0 and before): not installed, exit code 7. Silent, it waits first: an update starts the
// installer as EyeCanSee closes. Silent, the message also goes above every window ($40000,
// MB_TOPMOST, passed on to MessageBox): Windows left it behind the EyeCanSee just opened, with only
// a button blinking in the taskbar (Windows 11, 22/12).
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  App, Exe: String;
  Tenths, Buttons: Integer;
begin
  Result := '';
  App := ExpandConstant('{app}');
  if IsAdminInstallMode and not UnderProgramFiles(App) and IsLink(App) then
  begin
    Result := FmtMessage(CustomMessage('FolderIsALink'), [App]);
    Log(Result);
    if WizardSilent then
    begin
      SuppressibleMsgBox(Result, mbError, MB_OK or $40000, IDOK);
      Result := SetupMessage(msgSetupAborted);
    end;
    Exit;
  end;
  if HasOtherFiles(App) then
  begin
    Result := FmtMessage(CustomMessage('FolderNotEmpty'), [App]);
    Log(Result);
    Exit;
  end;
  Exe := ExpandConstant('{app}\eyecansee.exe');
  Tenths := 0;
  Buttons := MB_OKCANCEL;
  if WizardSilent then
  begin
    Tenths := 50;
    Buttons := MB_OKCANCEL or $40000;
  end;
  while (Result = '') and StillInUse(Exe, Tenths) do
  begin
    Log(Exe + ' is in use');
    if SuppressibleMsgBox(FmtMessage(SetupMessage(msgSetupAppRunningError), ['EyeCanSee']), mbError, Buttons, IDCANCEL) <> IDOK then
      Result := SetupMessage(msgSetupAborted);
    Tenths := 50;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  App: String;
begin
  App := ExpandConstant('{app}');
  if CurStep = ssInstall then
  begin
    WasHere := InstalledVersionIn(HKLM, App) <> '';
    OldMagickHere := CarriedMagick(InstalledVersionIn(HKLM, App)) or CarriedMagick(InstalledVersionIn(HKCU, App));
    HadDesktopIcon := ChoseDesktopIcon(App);
    Cleared := WasCleared(App);
    Own := FolderIsOurs(App);
    SetRights := IsAdminInstallMode and not UnderProgramFiles(App);
  end
  else if (CurStep = ssPostInstall) and SetRights then
  begin
    // Kept for the next update, in the uninstall key just written, gone with it.
    if Own and Cleared then
      RegWriteStringValue(HKLM, ExpandConstant(UninstallKey), 'EyeCanSee: Cleared', '1');
    SecureOurFiles(App, Own);
    if Own and WasHere then
      SetLibrariesAside(App);
  end;
end;

// Whose the folder is, kept for the updates (IN1): "Inno Setup CodeFile: OwnFolder" in the
// uninstall key, gone with it.
procedure RegisterPreviousData(PreviousDataKey: Integer);
var
  Value: String;
begin
  Value := '0';
  if Own then
    Value := '1';
  SetPreviousData(PreviousDataKey, 'OwnFolder', Value);
end;

// REC (#396): on Windows the PDF engine starts in a box of its own, an AppContainer whose profile
// Windows keeps for the user who opened a PDF (src/pdf_engine/appcontainer.rs, NAME): the folder
// %LOCALAPPDATA%\Packages\eyecansee.pdfengine and a key under HKCU\Software\Classes\Local Settings\
// Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings. DeleteAppContainerProfile (Windows
// 8 and later) takes both away; the permission the box had on the engine's folder goes with that
// folder ([UninstallDelete]). Loaded only when called (delayload): a Windows without it raises an
// error, caught below.
function DeleteAppContainerProfile(Name: String): Integer;
  external 'DeleteAppContainerProfile@userenv.dll stdcall delayload uninstallonly';

// The box's profile of the user who uninstalls, theirs as their HKCU is: installed for all users
// and uninstalled by another account (an administrator's), that account's, and the profile of
// whoever opened the PDFs stays; so do those of the other users of the computer. Not there (no PDF
// opened) or not taken away: only logged, uninstalling goes on. Not with the components left to
// another copy, whose box it is too.
procedure RemovePdfBox;
var
  Code: Integer;
begin
  if Aside <> '' then
    Exit;
  try
    Code := DeleteAppContainerProfile('EyeCanSee.PdfEngine');
    Log('DeleteAppContainerProfile(EyeCanSee.PdfEngine): 0x' + Format('%.8x', [Code]));
  except
    Log('DeleteAppContainerProfile(EyeCanSee.PdfEngine) not called: ' + GetExceptionMessage);
  end;
end;

// The keys of the types registered that are left empty, those of each type in "Open with" and in the
// right-click menu (audit 0.80.0 P30.4): [Registry] takes away EyeCanSee's values only. One with
// anything in it, of Windows or of other programs, stays.
procedure RemoveEmptyKeys;
var
  I: Integer;
  Key: String;
begin
  for I := 0 to GetArrayLength(Types) - 1 do
    if Copy(Types[I], 1, 1) = '.' then
    begin
      Key := 'Software\Classes\' + Types[I];
      RegDeleteKeyIfEmpty(HKA, Key + '\OpenWithProgids');
      RegDeleteKeyIfEmpty(HKA, Key);
      Key := 'Software\Classes\SystemFileAssociations\' + Types[I];
      RegDeleteKeyIfEmpty(HKA, Key + '\shell');
      RegDeleteKeyIfEmpty(HKA, Key);
    end;
end;

// Uninstalled with EyeCanSee open, eyecansee.exe and its folder stayed, with no word on why and exit
// code 0. What AppMutex does in Inno Setup's own uninstaller, at the same point and with its own
// message ("... is currently running. Please close all instances of it now..."; suppressed, it
// cancels, exit code 1). Not AppMutex itself, which stops the installer too: that one asks on its own
// (PrepareToInstall), also for the versions that make no mutex. The mutex is made only by the copy
// that the installer put here (src/update/running.rs).
procedure CloseFirst;
begin
  while CheckForMutexes('EyeCanSee.Installed.Running') do
    if SuppressibleMsgBox(FmtMessage(SetupMessage(msgUninstallAppRunningError), ['EyeCanSee']), mbError, MB_OKCANCEL, IDCANCEL) <> IDOK then
      Abort;
end;

// COMDIS (D551): whether a copy of EyeCanSee that no uninstaller goes with, the zip or Scoop's, may use the
// components in Dir: it left a mark there with the path of its exe (src/component/copies.rs). In doubt it
// does: a mark that cannot be read or is empty, or a drive that is not connected now.
function ComponentsShared(Dir: String): Boolean;
var
  Find: TFindRec;
  Lines: TArrayOfString;
  Exe: String;
begin
  Result := False;
  if FindFirst(Dir + '\.copy-*', Find) then
  try
    repeat
      Exe := '';
      if LoadStringsFromFile(Dir + '\' + Find.Name, Lines) then
        if GetArrayLength(Lines) > 0 then
          Exe := Trim(Lines[0]);
      Result := (Exe = '') or FileExists(Exe) or not DirExists(AddBackslash(ExtractFileDrive(Exe)));
      if Result then
        Log('Components also used by: ' + Exe);
    until Result or not FindNext(Find);
  finally
    FindClose(Find);
  end;
end;

function Components: String;
begin
  Result := ExpandConstant('{localappdata}\EyeCanSee\components');
end;

// Used by another copy, the components are set aside under another name before anything is deleted:
// [UninstallDelete] deletes their folder whole, also as the older versions installed here before wrote
// it in the uninstall log, which no check added now can change. Refused while that copy has them open:
// it is asked to close, as in CloseFirst. Cut short before PutComponentsBack, EyeCanSee puts them back
// when it starts.
procedure SetComponentsAside;
begin
  if not ComponentsShared(Components) then
    Exit;
  Aside := Components + '-kept';
  while DirExists(Aside) do
    Aside := Aside + '-kept';
  while not RenameFile(Components, Aside) do
    if SuppressibleMsgBox(FmtMessage(SetupMessage(msgUninstallAppRunningError), ['EyeCanSee']), mbError, MB_OKCANCEL, IDCANCEL) <> IDOK then
      Abort;
end;

procedure PutComponentsBack;
begin
  if Aside = '' then
    Exit;
  if RenameFile(Aside, Components) then
    Log('Components left to another copy')
  else
    Log('Components still in ' + Aside);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usAppMutexCheck then
    CloseFirst
  else if CurUninstallStep = usUninstall then
  begin
    SetComponentsAside;
    RegGetValueNames(HKA, 'Software\EyeCanSee\Capabilities\FileAssociations', Types);
    RemoveOwnIcons(ExpandConstant('{userdesktop}'));
    // The public desktop only when installed for all users: it needs the rights it had.
    if IsAdminInstallMode then
      RemoveOwnIcons(ExpandConstant('{commondesktop}'));
  end
  // After the files: EyeCanSee and its PDF engine are closed by then.
  else if CurUninstallStep = usPostUninstall then
  begin
    RemovePdfBox;
    PutComponentsBack;
    RemoveEmptyKeys;
  end;
end;
