; The installer for Windows (specs/011-release/contracts/packages.md). For one person, without an
; administrator. Never in `Program Files (x86)`: `cmd` cannot run a path with spaces and brackets as a
; `credential_process` (009, research R3), so the folder is not asked for.
; ISCC /DVersion=<version> /DProgram=<paguri.exe> /O<out> paguri.iss

[Setup]
AppId={{6B1C0E57-6E0B-4B43-9C53-0B7D8C1F6A11}
AppName=Paguri
AppVersion={#Version}
AppPublisher=shoaldev
AppPublisherURL=https://github.com/shoaldev/paguri
DefaultDirName={localappdata}\Programs\Paguri
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; Closing its window only hides Paguri, so it is asked for below.
CloseApplications=no
OutputBaseFilename=paguri-{#Version}-windows-x86_64-setup
SetupIconFile=paguri.ico
UninstallDisplayIcon={app}\paguri.exe
WizardStyle=modern

[Files]
Source: "{#Program}"; DestDir: "{app}"; DestName: "paguri.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Paguri"; Filename: "{app}\paguri.exe"; AppUserModelID: "dev.shoal.Paguri"

[Run]
Filename: "{app}\paguri.exe"; Description: "{cm:LaunchProgram,Paguri}"; Flags: nowait postinstall skipifsilent

[Code]
const
  Runs = 'Paguri runs. Choose Quit in the menu of its tray icon, then try again.';
  Erase = 'Also remove your logins, access keys, sessions and settings of Paguri from this computer?';
  NotErased = 'Not everything could be removed. Install Paguri again and use: paguri erase --yes';

{ Windows lets nobody write to a program that runs. }
function IsRunning(): Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if FileExists(ExpandConstant('{app}\paguri.exe')) then
    try
      Stream := TFileStream.Create(ExpandConstant('{app}\paguri.exe'), fmOpenReadWrite or fmShareExclusive);
      Stream.Free;
    except
      Result := True;
    end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if IsRunning() then
    Result := Runs;
end;

function InitializeUninstall(): Boolean;
begin
  Result := not IsRunning();
  if not Result then
    SuppressibleMsgBox(Runs, mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Code: Integer;
begin
  if (Step = usUninstall) and (SuppressibleMsgBox(Erase, mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
    if not Exec(ExpandConstant('{app}\paguri.exe'), 'erase --yes', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      SuppressibleMsgBox(NotErased, mbError, MB_OK, IDOK);
end;
