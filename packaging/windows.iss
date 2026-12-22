[Setup]
AppId=dev.srcstart.studio
AppName=SrcStart
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\SrcStart
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=srcstart-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\srcstart.exe

[Files]
Source: "..\target\release\srcstart.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\srcstart-runner.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\SrcStart"; Filename: "{app}\srcstart.exe"; Parameters: "studio"
