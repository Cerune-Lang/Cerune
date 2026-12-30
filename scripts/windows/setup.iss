; Compile the verified kit, including its file hashes and license notices.
[Setup]
AppId=Cerune-Lang.Cerune
AppName=Cerune
AppVersion={#KitVersion}
AppPublisher=Cerune-Lang
AppPublisherURL=https://github.com/Cerune-Lang/Cerune
AppSupportURL=https://github.com/Cerune-Lang/Cerune/issues
DefaultDirName={localappdata}\Programs\Cerune
DisableDirPage=yes
UsePreviousAppDir=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=no
RestartApplications=no
ChangesEnvironment=yes
OutputBaseFilename=Cerune-{#KitVersion}-Setup-x64
SetupIconFile=cerune.ico
UninstallDisplayIcon={app}\cerune.exe
WizardStyle=modern
WizardSmallImageFile=..\..\docs\images\assets\OrganizationIcon.png
DisableFinishedPage=yes
Compression=lzma2
SolidCompression=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"

[CustomMessages]
english.Tools=Add Cerune and its GUI tools to my PATH (open a new terminal after installation)
japanese.Tools=ユーザーの PATH に Cerune と GUI ツールを追加する（インストール後にターミナルを開き直してください）
english.Occupied=This location is in use, contains a link or has been edited. Back up your work first. Restore any modified kit files and try again.
japanese.Occupied=使用中の場所、リンク、または編集したファイルがあります。作業内容を退避し、変更したファイルを元に戻してから再実行してください。
english.PathError=Unable to safely update your PATH. Check your user environment settings.
japanese.PathError=PATH を安全に更新できません。ユーザー環境変数を確認してください。

[Tasks]
Name: "path"; Description: "{cm:Tools}"

[Registry]
Root: HKCU; Subkey: "Software\Cerune-Lang\Cerune\Setup"; ValueType: string; ValueName: "Inventory"; ValueData: "{#ReceiptHash}"; Flags: uninsdeletevalue uninsdeletekeyifempty

[Files]
Source: "{#Receipt}"; DestDir: "{app}"; DestName: "cerune-files.sha256"; Flags: ignoreversion
Source: "{#Kit}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Code]
const
  Settings = 'Software\Cerune-Lang\Cerune\Setup';
  MachineEnv = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment';
  ReparsePoint = $400;
var
  PathFailed: Boolean;

// Query the original registry type without expanding %variables%.
function RegGetValue(Key: LongWord; SubKey, Name: String; Flags: Cardinal;
  var Kind: Cardinal; Data: Integer; var Bytes: Cardinal): Integer;
  external 'RegGetValueW@advapi32.dll stdcall';
function ExpandStrings(Source, Dest: String; Size: Cardinal): Cardinal;
  external 'ExpandEnvironmentStringsW@kernel32.dll stdcall';
function Attributes(Name: String): Cardinal;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function Comparable(Value: String): String;
var
  Buffer: String;
  Size: Cardinal;
begin
  SetLength(Buffer, 32768);
  Size := ExpandStrings(Value, Buffer, Length(Buffer));
  if (Size > 0) and (Size <= 32768) then
    Value := Copy(Buffer, 1, Size - 1);
  Result := RemoveBackslashUnlessRoot(RemoveQuotes(Trim(Value)));
end;

function ContainsDir(Value, Dir: String): Boolean;
var
  N: Integer;
begin
  Result := True;
  Value := Value + ';';
  while Value <> '' do begin
    N := Pos(';', Value);
    if CompareText(Comparable(Copy(Value, 1, N - 1)), Dir) = 0 then exit;
    Delete(Value, 1, N);
  end;
  Result := False;
end;

procedure UpdateEntry(var Value: String; SystemPath, Dir: String;
  Enable: Boolean; Flag: Cardinal; var Owned: Cardinal);
var
  N: Integer;
begin
  if Enable then begin
    if not (ContainsDir(Value, Dir) or ContainsDir(SystemPath, Dir)) then begin
      if Value <> '' then Value := ';' + Value;
      Value := Dir + Value;
      Owned := Owned or Flag;
    end;
  end else if (Owned and Flag) <> 0 then begin
    // Only remove one exact entry that this installer added.
    N := Pos(';' + Dir + ';', ';' + Value + ';');
    if N = 1 then Delete(Value, 1, Length(Dir) + 1)
    else if N > 1 then Delete(Value, N - 1, Length(Dir) + 1);
    Owned := Owned and (not Flag);
  end;
end;

function ReadPath(var Value: String; var Kind: Cardinal): Boolean;
var
  Bytes: Cardinal;
begin
  Kind := 0;
  Value := '';
  Result := True;
  if RegValueExists(HKCU, 'Environment', 'Path') then begin
    Bytes := 0;
    Result := (RegGetValue(HKCU, 'Environment', 'Path', $10000006, Kind, 0, Bytes) = 0)
      and RegQueryStringValue(HKCU, 'Environment', 'Path', Value);
  end;
end;

function SaveOwnership(Owned: Cardinal): Boolean;
begin
  if (Owned and 3) <> 0 then
    Result := RegWriteDWordValue(HKCU, Settings, 'Owned', Owned)
  else
    Result := not RegValueExists(HKCU, Settings, 'Owned') or RegDeleteValue(HKCU, Settings, 'Owned');
end;

procedure UpdatePath(Enable: Boolean);
var
  Old, Value, SystemPath, Dir: String;
  Kind, Before, Owned: Cardinal;
  Ok: Boolean;
begin
  Before := 0;
  RegQueryDWordValue(HKCU, Settings, 'Owned', Before);
  if not Enable and (Before = 0) then exit;
  Dir := ExpandConstant('{app}');
  if not ReadPath(Old, Kind) then RaiseException(CustomMessage('PathError'));
  Owned := Before;
  if Kind = 0 then Owned := Owned or 4;
  SystemPath := '';
  RegQueryStringValue(HKLM, MachineEnv, 'Path', SystemPath);
  Value := Old;
  UpdateEntry(Value, SystemPath, Dir + '\gui', Enable, 2, Owned);
  UpdateEntry(Value, SystemPath, Dir, Enable, 1, Owned);
  if not SaveOwnership(Owned) then RaiseException(CustomMessage('PathError'));
  if Value <> Old then begin
    if (Value = '') and ((Owned and 4) <> 0) then
      Ok := RegDeleteValue(HKCU, 'Environment', 'Path')
    else if Kind = 1 then
      Ok := RegWriteStringValue(HKCU, 'Environment', 'Path', Value)
    else
      Ok := RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Value);
    if not Ok then begin
      SaveOwnership(Before);
      RaiseException(CustomMessage('PathError'));
    end;
  end;
end;

function HasLink(Dir: String): Boolean;
var
  Item: TFindRec;
begin
  Result := True;
  if (Attributes(Dir) and ReparsePoint) <> 0 then exit;
  if FindFirst(Dir + '\*', Item) then try
    repeat
      if (Item.Name <> '.') and (Item.Name <> '..') then begin
        if (Item.Attributes and ReparsePoint) <> 0 then exit;
        if (Item.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then
          if HasLink(Dir + '\' + Item.Name) then exit;
      end;
    until not FindNext(Item);
  finally
    FindClose(Item);
  end;
  Result := False;
end;

// Use the previous installer's list to protect edited files. A missing
// file can be restored by re-running Setup. Unknown files stay in place.
function CheckInstalled(Dir: String; Updating: Boolean): String;
var
  Hash, RecordPath, Name: String;
  Old, Next: TArrayOfString;
  I: Integer;
  Files: TStringList;
begin
  RecordPath := Dir + '\cerune-files.sha256';
  Result := RecordPath;
  if HasLink(Dir) or not RegQueryStringValue(HKCU, Settings, 'Inventory', Hash)
     or not FileExists(RecordPath) or (CompareText(GetSHA256OfFile(RecordPath), Hash) <> 0)
     or not LoadStringsFromFile(RecordPath, Old) then exit;
  Files := TStringList.Create;
  try
    for I := 0 to GetArrayLength(Old) - 1 do begin
      Name := Copy(Old[I], 67, Length(Old[I]));
      Files.Add(Name);
      Result := Dir + '\' + Name;
      if DirExists(Result) or (FileExists(Result) and
        (CompareText(GetSHA256OfFile(Result), Copy(Old[I], 1, 64)) <> 0)) then exit;
    end;
    if Updating then begin
      ExtractTemporaryFile('cerune-files.sha256');
      if not LoadStringsFromFile(ExpandConstant('{tmp}\cerune-files.sha256'), Next) then exit;
      for I := 0 to GetArrayLength(Next) - 1 do begin
        Name := Copy(Next[I], 67, Length(Next[I]));
        Result := Dir + '\' + Name;
        if (Files.IndexOf(Name) < 0) and (FileExists(Result) or DirExists(Result)) then exit;
      end;
    end;
    Result := '';
  finally
    Files.Free;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Dir, Problem, Value: String;
  Kind: Cardinal;
begin
  Dir := ExpandConstant('{app}');
  Problem := '';
  if Dir <> ExpandConstant('{localappdata}\Programs\Cerune') then Problem := Dir
  else if DirExists(Dir) then Problem := CheckInstalled(Dir, True);
  if Problem <> '' then
    Result := CustomMessage('Occupied') + #13#10 + Problem
  else if WizardIsTaskSelected('path') and
    ((Pos(';', Dir) > 0) or (Pos('%', Dir) > 0) or not ReadPath(Value, Kind)) then
    Result := CustomMessage('PathError');
end;

function InitializeUninstall(): Boolean;
var
  Problem: String;
begin
  Problem := CheckInstalled(ExpandConstant('{app}'), False);
  Result := Problem = '';
  if not Result then SuppressibleMsgBox(CustomMessage('Occupied') + #13#10 + Problem,
    mbError, MB_OK, IDOK);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then begin
    PathFailed := True;
    UpdatePath(WizardIsTaskSelected('path'));
    PathFailed := False;
  end;
end;

function GetCustomSetupExitCode(): Integer;
begin
  if PathFailed then Result := 12 else Result := 0;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then UpdatePath(False);
end;
