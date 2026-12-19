#define MyAppName "mdir-next"
#define MyAppVersion "0.1.0"
#define MyAppExeName "mdir-next.exe"

[Setup]
AppId={{8F3C1A62-7B94-4E21-9D50-2C6A1B8E4F70}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=mdir-next
DefaultDirName={localappdata}\Programs\mdir-next
DefaultGroupName=mdir-next
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=mdir-next-{#MyAppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName=mdir-next
ChangesEnvironment=yes
MinVersion=10.0
SetupLogging=yes
CloseApplications=yes
RestartIfNeededByRun=no
InfoBeforeFile=읽어보기.txt

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "desktopicon"; Description: "바탕 화면 바로 가기 만들기"; GroupDescription: "바로 가기:"; Flags: unchecked
Name: "addpath"; Description: "명령 창에서 mdir 로 실행할 수 있게 PATH에 넣기"; GroupDescription: "실행:"; Flags: checkedonce
Name: "psprofile"; Description: "PowerShell에서 mdir 입력 시 종료한 폴더로 이동"; GroupDescription: "실행:"; Flags: unchecked

[Files]
Source: "..\target\release\mdir-next.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "mdir.cmd"; DestDir: "{app}"; Flags: ignoreversion
Source: "mdir.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "읽어보기.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme
Source: "config.toml"; DestDir: "{%USERPROFILE}\.config\mdir-next"; Flags: onlyifdoesntexist uninsneveruninstall

[Icons]
Name: "{autoprograms}\mdir-next"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{userdocs}"; Comment: "두 창 파일 관리자"
Name: "{autodesktop}\mdir-next"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{userdocs}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "mdir-next 실행"; Flags: nowait postinstall skipifsilent; WorkingDir: "{userdocs}"

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addpath; Check: NeedsAddPath(ExpandConstant('{app}'))

[Code]
function NeedsAddPath(Param: string): Boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Uppercase(Param) + ';', ';' + Uppercase(OrigPath) + ';') = 0;
end;

procedure RemovePath(Param: string);
var
  OrigPath: string;
  NewPath: string;
  Needle: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', OrigPath) then
    exit;
  Needle := ';' + Uppercase(Param) + ';';
  NewPath := ';' + OrigPath + ';';
  if Pos(Needle, Uppercase(NewPath)) = 0 then
    exit;
  StringChangeEx(NewPath, ';' + Param + ';', ';', True);
  if (Length(NewPath) > 0) and (NewPath[1] = ';') then
    Delete(NewPath, 1, 1);
  if (Length(NewPath) > 0) and (NewPath[Length(NewPath)] = ';') then
    Delete(NewPath, Length(NewPath), 1);
  RegWriteStringValue(HKCU, 'Environment', 'Path', NewPath);
end;

procedure AddProfileLine();
var
  ProfilePath: string;
  Line: string;
  Existing: AnsiString;
begin
  ProfilePath := ExpandConstant('{userdocs}\PowerShell\Microsoft.PowerShell_profile.ps1');
  if not DirExists(ExtractFileDir(ProfilePath)) then
    ProfilePath := ExpandConstant('{userdocs}\WindowsPowerShell\Microsoft.PowerShell_profile.ps1');
  ForceDirectories(ExtractFileDir(ProfilePath));
  Line := '. "' + ExpandConstant('{app}\mdir.ps1') + '"';
  Existing := '';
  if FileExists(ProfilePath) then
    LoadStringFromFile(ProfilePath, Existing);
  if Pos(Line, Existing) = 0 then
    SaveStringToFile(ProfilePath, Existing + #13#10 + Line + #13#10, True);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('psprofile') then
    AddProfileLine();
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemovePath(ExpandConstant('{app}'));
end;
