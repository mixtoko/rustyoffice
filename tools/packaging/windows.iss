; Inno Setup script for RustyOffice. Built by windows.sh, which passes:
;   /DVersion=…  /DArch=x64|arm64  /DSrc=<folder with the files>  /DOut=<output folder>
;   /DMark=<file that says that this installer put it there>
; Installs per user by default (no administrator needed), adds a Start menu shortcut
; per component and offers every document type in "Open with" without taking the
; default from any other program.
#ifndef Version
  #error Pass /DVersion
#endif

[Setup]
AppId={{DD91717E-6B37-4964-943F-CF24AF375D5A}
AppName=RustyOffice
AppVersion={#Version}
AppVerName=RustyOffice {#Version}
AppPublisher=RustyOffice contributors
AppPublisherURL=https://github.com/mixtoko/rustyoffice
AppSupportURL=https://github.com/mixtoko/rustyoffice/issues
DefaultDirName={autopf}\RustyOffice
DefaultGroupName=RustyOffice
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
ChangesAssociations=yes
LicenseFile={#Src}\LICENSE.txt
SetupIconFile={#Src}\icons\rustyoffice.ico
UninstallDisplayIcon={app}\icons\rustyoffice.ico
UninstallDisplayName=RustyOffice
OutputDir={#Out}
OutputBaseFilename=rustyoffice-{#Version}-windows-{#Arch}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "{#Src}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion
Source: "{#Mark}"; DestDir: "{app}"; DestName: "installed-from.txt"; Flags: ignoreversion

#include "registry.iss"

[Run]
Filename: "{app}\rustyoffice.exe"; Description: "Open RustyOffice"; Flags: nowait postinstall skipifsilent
; The program itself started this installer, and people were using it.
Filename: "{app}\rustyoffice.exe"; Flags: nowait runasoriginaluser; Check: Reopens

[Code]
function Reopens: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:REOPEN|0}') = '1');
end;

{ The MSI package uses the same folder and registry entries: only one of them at a time. }
function InitializeSetup: Boolean;
begin
  Result := not RegValueExists(HKCU, 'Software\RustyOffice\Installer', 'Msi');
  if Result and IsWin64 then
    Result := not RegValueExists(HKLM64, 'Software\RustyOffice\Installer', 'Msi');
  if not Result then
    SuppressibleMsgBox('RustyOffice was installed with its .msi package. Uninstall it first from Settings > Apps, then run this installer.', mbError, MB_OK, IDOK);
end;
