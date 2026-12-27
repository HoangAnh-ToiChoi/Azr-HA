; Azr-HA installer (separate identity from the original Azr: own AppId and folder,
; so installing Azr-HA never replaces an Azr install).
; Built by scripts/make-release.ps1:  ISCC /DPayloadDir=<staging> /DOutputPath=<dir> installer-ha.iss

#ifndef PayloadDir
  #error PayloadDir must point to the staged app folder.
#endif
#ifndef OutputPath
  #error OutputPath must point to the output folder.
#endif
#ifndef AppVer
  #define AppVer "0.1.13"
#endif

[Setup]
AppId={{6E0B7C2A-4F1D-4C8B-9A3E-2D5F8B1C7A40}
AppName=Azr-HA
AppVersion={#AppVer}
AppPublisher=HoangAnh-ToiChoi (fork of Azr by Ericismee)
AppPublisherURL=https://github.com/HoangAnh-ToiChoi/Azr-HA
DefaultDirName={localappdata}\Programs\Azr-HA
; The user picks the folder (default needs no admin rights) and must accept the
; PolyForm Noncommercial license of the original Azr before installing.
DisableDirPage=no
UsePreviousAppDir=yes
LicenseFile={#PayloadDir}\LICENSE.md
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
OutputDir={#OutputPath}
OutputBaseFilename=Azr-HA-Setup-Windows11-x64
SetupIconFile={#PayloadDir}\azr.ico
UninstallDisplayIcon={app}\azr.exe
UninstallDisplayName=Azr-HA
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Azr may be running (updating): close it before copying files.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
; --open-settings: when Azr-HA already runs, the shortcut opens its Settings
; (without it the second launch quietly exits and nothing appears).
Name: "{userprograms}\Azr-HA"; Filename: "{app}\azr.exe"; Parameters: "--open-settings"; WorkingDir: "{app}"

[Run]
Filename: "{app}\azr.exe"; Parameters: "--open-settings"; Description: "{cm:LaunchProgram,Azr-HA}"; Flags: nowait postinstall

[UninstallRun]
; Stop only the Azr running from THIS folder: killing by name also closed another
; Azr copy on the same machine.
Filename: "powershell.exe"; Parameters: "-NoProfile -WindowStyle Hidden -Command ""Get-Process azr,azr-guard -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -like '{app}\*' } | Stop-Process -Force"""; Flags: runhidden; RunOnceId: "StopAzr"
; The admin helper lives in Program Files: Windows asks once to remove it (no
; prompt when it was never installed).
Filename: "{app}\azr.exe"; Parameters: "--admin-remove"; Flags: skipifdoesntexist; RunOnceId: "RemoveAdminHelper"
