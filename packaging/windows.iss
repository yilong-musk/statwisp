[Setup]
AppId=StatWisp
AppName=StatWisp
AppVersion={#AppVersion}
AppPublisher=StatWisp
AppPublisherURL=https://github.com/yilong-musk/statwisp
DefaultDirName={localappdata}\Programs\StatWisp
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\dist
OutputBaseFilename=StatWisp-{#AppVersion}-windows-x86_64-setup
UninstallDisplayIcon={app}\statwisp.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "..\target\release\statwisp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\StatWisp"; Filename: "{app}\statwisp.exe"
