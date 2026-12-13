#define AppName "LumaView"
#define AppVersion GetEnv("LUMAVIEW_VERSION")
#if AppVersion == ""
  #define AppVersion "0.1.0"
#endif
#define AppPublisher "LumaView"
#define AppExeName "lumaview.exe"

[Setup]
AppId={{8E1C8E7B-6A0A-4C61-9A2D-9F4A2A8D8F51}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
SetupIconFile=assets\icon.ico
DefaultDirName={autopf}\LumaView
DefaultGroupName={#AppName}
OutputDir=dist
Compression=lzma
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
ChangesAssociations=yes
UninstallDisplayIcon={app}\{#AppExeName}

[Files]
Source: "target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "associations"; Description: "Set LumaView as the default image viewer for:"; GroupDescription: "File associations:"
Name: "associations\jpg"; Description: "JPG / JPEG"; Flags: checkedonce
Name: "associations\png"; Description: "PNG"; Flags: checkedonce
Name: "associations\bmp"; Description: "BMP"; Flags: checkedonce
Name: "associations\gif"; Description: "GIF"; Flags: checkedonce
Name: "associations\webp"; Description: "WebP"; Flags: checkedonce
Name: "associations\tga"; Description: "TGA"; Flags: checkedonce

[Registry]
; LumaView image file association.
Root: HKCU; Subkey: "Software\Classes\LumaView.Image"; ValueType: string; ValueName: ""; ValueData: "LumaView Image"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\LumaView.Image\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icon.ico,0"
Root: HKCU; Subkey: "Software\Classes\LumaView.Image\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""

; Register LumaView in Windows Default Apps.
Root: HKCU; Subkey: "Software\LumaView\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Lightweight desktop image viewer"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tga"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "LumaView"; ValueData: "Software\LumaView\Capabilities"; Flags: uninsdeletevalue

; Register LumaView in Windows Default Apps.
Root: HKCU; Subkey: "Software\LumaView\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Lightweight desktop image viewer"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "LumaView.Image"
Root: HKCU; Subkey: "Software\LumaView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tga"; ValueData: "LumaView.Image"

Root: HKCU; Subkey: "Software\Classes\.jpg"; ValueType: string; ValueName: ""; ValueData: "LumaView.Image"; Tasks: associations\jpg
Root: HKCU; Subkey: "Software\Classes\.jpeg"; ValueType: string; ValueName: ""; ValueData: "LumaView.Image"; Tasks: associations\jpg
Root: HKCU; Subkey: "Software\Classes\.png"; ValueType: string; ValueName: ""; ValueData: "LumaView.Image"; Tasks: associations\png
Root: HKCU; Subkey: "Software\Classes\.bmp"; ValueType: string; ValueName: ""; ValueData: "LumaView.Image"; Tasks: associations\bmp
Root: HKCU; Subkey: "Software\Classes\.gif"; ValueType: string; ValueName: ""; ValueData: "LumaView.Image"; Tasks: associations\gif
Root: HKCU; Subkey: "Software\Classes\.webp"; ValueType: string; ValueName: ""; ValueData: "LumaView.Image"; Tasks: associations\webp
Root: HKCU; Subkey: "Software\Classes\.tga"; ValueType: string; ValueName: ""; ValueData: "LumaView.Image"; Tasks: associations\tga

Root: HKCU; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "LumaView.Image"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associations\jpg
Root: HKCU; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "LumaView.Image"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associations\jpg
Root: HKCU; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "LumaView.Image"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associations\png
Root: HKCU; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "LumaView.Image"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associations\bmp
Root: HKCU; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "LumaView.Image"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associations\gif
Root: HKCU; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "LumaView.Image"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associations\webp
Root: HKCU; Subkey: "Software\Classes\.tga\OpenWithProgids"; ValueType: string; ValueName: "LumaView.Image"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associations\tga

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"

[Run]
Filename: "ms-settings:defaultapps"; Description: "Choose LumaView as the default image viewer"; Flags: postinstall shellexec skipifsilent
Filename: "{app}\{#AppExeName}"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent

[Code]
procedure SHChangeNotify(wEventId: Integer; uFlags: Integer; dwItem1, dwItem2: Integer);
  external 'SHChangeNotify@shell32.dll stdcall';

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    SHChangeNotify($08000000, 0, 0, 0);
end;
