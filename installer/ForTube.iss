[Setup]
AppId=io.github.asta7777777.fortube
AppName=ForTube
AppVersion={#AppVersion}
AppPublisher=Asta7777777
AppPublisherURL=https://github.com/Asta7777777/fortube
AppUpdatesURL=https://github.com/Asta7777777/fortube/releases/latest
DefaultDirName={localappdata}\Programs\ForTube
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
MinVersion=10.0
WizardStyle=modern
LanguageDetectionMethod=uilanguage
ShowLanguageDialog=no
UsePreviousLanguage=no
OutputDir=..\out
OutputBaseFilename=ForTube-Setup
SetupIconFile=..\assets\ForTube.ico
UninstallDisplayIcon={app}\ForTube.exe
VersionInfoVersion={#AppVersion}.0
Compression=lzma2/fast
SolidCompression=yes
RestartApplications=no
CloseApplicationsFilter=ForTube.exe

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"; LicenseFile: "terms-en.txt"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"; LicenseFile: "terms-ru.txt"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\payload\ForTube.exe"; DestDir: "{app}"; Flags: ignoreversion
[InstallDelete]
Type: files; Name: "{app}\ForTube-tools\yt-dlp.exe"
Type: files; Name: "{app}\ForTube-tools\yt-dlp.tar.gz"
Type: files; Name: "{app}\ForTube-tools\LICENSE"
Type: files; Name: "{app}\ForTube-tools\THIRD_PARTY_LICENSES.txt"
Type: dirifempty; Name: "{app}\ForTube-tools"

[Icons]
Name: "{userprograms}\ForTube"; Filename: "{app}\ForTube.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\ForTube"; Filename: "{app}\ForTube.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\ForTube.exe"; Description: "{cm:LaunchProgram,ForTube}"; Flags: nowait postinstall skipifsilent

Filename: "{app}\ForTube.exe"; Parameters: "--watch"; Check: ResumeTray; Flags: nowait

[Code]
function ResumeTray(): Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RETRAY|0}') = '1');
end;

const
  RunPath = 'Software\Microsoft\Windows\CurrentVersion\Run';

function InstalledCommand(): String;
begin
  Result := '"' + ExpandConstant('{app}\ForTube.exe') + '" --watch';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Value, Suffix: String;
begin
  if (CurStep = ssPostInstall) and RegQueryStringValue(HKCU, RunPath, 'ForTube', Value) then
  begin
    Suffix := '\fortube.exe" --watch';
    if (Length(Value) > Length(Suffix)) and
       (Copy(Value, 1, 1) = '"') and
       (Lowercase(Copy(Value, Length(Value) - Length(Suffix) + 1, Length(Suffix))) = Suffix) then
      RegWriteStringValue(HKCU, RunPath, 'ForTube', InstalledCommand());
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Value: String;
begin
  if (CurUninstallStep = usUninstall) and RegQueryStringValue(HKCU, RunPath, 'ForTube', Value) then
    if CompareText(Value, InstalledCommand()) = 0 then
      RegDeleteValue(HKCU, RunPath, 'ForTube');
end;
