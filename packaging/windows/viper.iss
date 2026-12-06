; Inno Setup script for the Viper Music installer. scripts/build.sh windows compiles it with
; /DVersion=<version> /DSource=<path to the app's .exe> /O<output folder>.
;
; The app installs for the current user only, into a folder it can write, so it can update itself
; the same way the standalone .exe does.

#ifndef Version
  #error Pass /DVersion=<version>
#endif
#ifndef Source
  #error Pass /DSource=<path to the app's .exe>
#endif

[Setup]
AppId={{6B7A3D52-1F0C-4E0B-9A5E-5C1D0C9B7E21}
AppName=Viper Music
AppVersion={#Version}
AppPublisher=Viper Music
AppPublisherURL=https://github.com/PolarisPyra/ViperMusic
DefaultDirName={localappdata}\Programs\Viper Music
DefaultGroupName=Viper Music
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=Viper-Music-Setup-x86_64
SetupIconFile=..\..\assets\logo.ico
UninstallDisplayIcon={app}\Viper Music.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Source}"; DestDir: "{app}"; DestName: "Viper Music.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Viper Music"; Filename: "{app}\Viper Music.exe"
Name: "{autodesktop}\Viper Music"; Filename: "{app}\Viper Music.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Viper Music.exe"; Description: "{cm:LaunchProgram,Viper Music}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Left behind by self-updates: the replaced copy and any unfinished download.
Type: files; Name: "{app}\Viper Music.old"
Type: files; Name: "{app}\Viper Music.download"
