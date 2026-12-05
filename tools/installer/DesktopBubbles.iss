; Build with tools/Build-Installer.ps1. PreviewOnly removes the entire payload and
; every installation action at compile time; it is safe beside a running app.
#ifndef PreviewOnly
  #define PreviewOnly "0"
#endif
#ifndef TestBuild
  #define TestBuild "0"
#endif
#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef OutputPath
  #error OutputPath is required
#endif
#ifndef OutputName
  #error OutputName is required
#endif
#define RepoRoot AddBackslash(SourcePath) + "..\.."

[Setup]
#if TestBuild == "1"
AppId=DesktopBubbles.InstallerFixture
DefaultDirName={#TestRoot}\Program
CreateUninstallRegKey=no
#else
AppId={{A47AA47E-3E32-4A89-A51B-407DFA0A0902}
DefaultDirName={localappdata}\Programs\DesktopBubbles
#endif
#if PreviewOnly == "1"
AppName=DesktopBubbles Setup-Vorschau
CreateAppDir=no
Uninstallable=no
CreateUninstallRegKey=no
#else
AppName=DesktopBubbles
UninstallDisplayIcon={app}\DesktopBubbles.exe
#endif
AppVersion={#AppVersion}
AppPublisher=Hendrik4K
AppPublisherURL=https://github.com/Hendrik4K/DesktopBubbles
AppSupportURL=https://github.com/Hendrik4K/DesktopBubbles/issues
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
UsePreviousAppDir=no
UsePreviousGroup=no
UsePreviousTasks=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=yes
LicenseFile={#RepoRoot}\LICENSE
WizardStyle=modern dynamic windows11
WizardSizePercent=110,110
WizardSmallImageFile={#RepoRoot}\src\DesktopBubbles\Assets\DesktopBubbles.png
WizardSmallImageFileDynamicDark={#RepoRoot}\src\DesktopBubbles\Assets\DesktopBubbles.png
SetupIconFile={#RepoRoot}\src\DesktopBubbles\Assets\DesktopBubbles.ico
CloseApplications=no
RestartApplications=no
AlwaysRestart=no
Compression=lzma2/fast
SolidCompression=yes
OutputDir={#OutputPath}
OutputBaseFilename={#OutputName}
UninstallDisplayName=DesktopBubbles
; The language dialog starts on the Windows display language; anything else falls back to English.
ShowLanguageDialog=yes
LanguageDetectionMethod=uilanguage

[Languages]
Name: english; MessagesFile: compiler:Default.isl
Name: german; MessagesFile: compiler:Languages\German.isl

[Messages]
; Same du-form and words as the app; the stock German texts address the user formally.
german.SelectLanguageTitle=Sprache wählen
german.SelectLanguageLabel=In welcher Sprache soll die Einrichtung laufen?
german.WizardLicense=Lizenz
german.LicenseLabel=DesktopBubbles ist kostenlos und quelloffen (MIT-Lizenz).
german.LicenseLabel3=Bitte lies die Lizenz und bestätige sie, um weiterzumachen.
german.LicenseAccepted=Ich &akzeptiere die Lizenz
german.LicenseNotAccepted=Ich &lehne die Lizenz ab
german.WizardSelectTasks=Wo soll DesktopBubbles zu finden sein?
german.SelectTasksDesc=Symbol und Startmenü
german.SelectTasksLabel2=Beides ist empfohlen. Was du abwählst, kannst du später durch erneutes Ausführen der Einrichtung nachholen.
german.WizardReady=Bereit zur Installation
german.ReadyLabel1=Das passiert jetzt:
german.ReadyLabel2a=Klicke auf „Installieren“, um zu beginnen, oder auf „Zurück“, um etwas zu ändern.
german.ReadyLabel2b=Klicke auf „Installieren“, um zu beginnen.
german.ReadyMemoTasks=Außerdem:
german.WizardPreparing=Installation wird vorbereitet
german.PreparingDesc=DesktopBubbles wird für die Installation vorbereitet.
german.WizardInstalling=Wird installiert …
german.InstallingLabel=Einen Moment, DesktopBubbles wird installiert.
german.FinishedHeadingLabel=Läuft.
german.FinishedLabelNoIcons=DesktopBubbles ist eingerichtet.
german.FinishedLabel=DesktopBubbles ist eingerichtet. Du findest es im Startmenü und über die Windows-Suche.
german.ClickFinish=Klicke auf „Fertigstellen“, um die Einrichtung zu schließen.
german.ExitSetupTitle=Einrichtung beenden
german.ExitSetupMessage=Die Einrichtung ist noch nicht fertig. Wenn du jetzt beendest, wird DesktopBubbles nicht installiert.%n%nDu kannst die Einrichtung später einfach erneut starten.%n%nJetzt beenden?
english.WizardLicense=License
english.LicenseLabel=DesktopBubbles is free and open source (MIT license).
english.LicenseLabel3=Please read the license and accept it to continue.
english.LicenseAccepted=I &accept the license
english.LicenseNotAccepted=I &do not accept the license
english.WizardSelectTasks=Where should DesktopBubbles show up?
english.SelectTasksDesc=Icon and Start menu
english.SelectTasksLabel2=Both are recommended. Anything you untick can be added later by running setup again.
english.ReadyLabel1=Here's what will happen:
english.ReadyLabel2a=Click Install to begin, or Back to change something.
english.ReadyLabel2b=Click Install to begin.
english.ReadyMemoTasks=Also:
english.FinishedHeadingLabel=Up and running.
english.FinishedLabelNoIcons=DesktopBubbles is set up.
english.FinishedLabel=DesktopBubbles is set up. You'll find it in the Start menu and in Windows Search.
english.ClickFinish=Click Finish to close setup.

[CustomMessages]
german.DesktopIcon=Symbol auf dem Desktop
german.StartMenuEntry=Eintrag im Startmenü (auch für die Windows-Suche)
german.OpenApp=DesktopBubbles öffnen
german.ReportProblem=Problem melden
german.PreviewCaption=DesktopBubbles Setup – Vorschau
german.PreviewLabel=VORSCHAU · keine Installation
german.PreviewClose=Schließen
german.PreviewDone=Beenden
german.PreviewIntro=VORSCHAU – es wird nichts installiert.
german.PreviewReady=VORSCHAU – keine Installation, keine Verknüpfungen, keine Änderungen an deinen Gruppen.
german.PreviewBlocked=Vorschau: Installation ist gesperrt.
german.WelcomeTitle=Mehr Platz für deinen Desktop.
german.WelcomeText=Viele Verknüpfungen. Eine Bubble.%n%nDesktopBubbles bringt App-Ordner auf deinen Windows-Desktop.%n%nDie Einrichtung installiert die App nur für dein Benutzerkonto, ohne Adminrechte. Sie legt ein Symbol auf dem Desktop und einen Eintrag im Startmenü an; beides kannst du gleich abwählen.
german.DataTitle=Deine Einrichtung bleibt erhalten.
german.DataDesc=Programm und persönliche Daten
german.DataExisting=Vorhandene Gruppen und Einstellungen gefunden. Sie bleiben beim Update erhalten.
german.DataNew=An diesem Ort sind noch keine Gruppen gespeichert. Andere portable Ordner werden nicht automatisch zusammengeführt.
german.DataProgram=Programm:
german.DataFolder=Deine Gruppen, Einstellungen und gesicherten Verknüpfungen:
german.DataBackup=Vor einem Update wird dieser Datenordner vollständig kopiert und geprüft; die neuesten 5 Sicherungen bleiben. Eine Deinstallation entfernt die Programmdateien, behält aber deine Daten und Sicherungen.
german.ReadyProgram=Programm:
german.ReadyData=Vorhandene Daten bleiben erhalten. Vor einem Update wird eine geprüfte Sicherung erstellt.
german.FixedFolder=Dieser Installer verwendet den festen Benutzer-Programmordner. Ein abweichendes Ziel wurde nicht übernommen.
german.CloseAppFirst=Bitte DesktopBubbles über das Tray-Menü → Beenden schließen und erneut versuchen. Die Programmdatei muss beschreibbar sein.
german.StillRunning=DesktopBubbles läuft noch. Die Installation wurde abgebrochen.
german.CloseAppUninstall=Bitte DesktopBubbles über das Tray-Menü → Beenden schließen und die Deinstallation erneut starten.
german.PathCheckFailed=Der Programmpfad kann nicht geprüft werden.
german.BackupFolderFailed=Der Sicherungsordner kann nicht erstellt werden.
german.BackupLink=Der Datenordner enthält einen Dateisystem-Link. Bitte die Daten vor dem Update manuell sichern.
german.BackupCopyFailed=Eine Datendatei kann nicht gesichert werden: %1
german.BackupUnconfirmed=Die Datensicherung konnte nicht bestätigt werden.
german.BackupChanged=Die Daten wurden während der Sicherung geändert.
german.BackupDataLink=Der Datenordner ist ein Dateisystem-Link.
german.BackupExists=Dieser Sicherungsordner existiert bereits. Bitte kurz warten und erneut versuchen.
english.DesktopIcon=Desktop icon
english.StartMenuEntry=Start menu entry (also for Windows Search)
english.OpenApp=Open DesktopBubbles
english.ReportProblem=Report a problem
english.PreviewCaption=DesktopBubbles Setup – Preview
english.PreviewLabel=PREVIEW · nothing is installed
english.PreviewClose=Close
english.PreviewDone=Done
english.PreviewIntro=PREVIEW – nothing will be installed.
english.PreviewReady=PREVIEW – no installation, no shortcuts, no changes to your groups.
english.PreviewBlocked=Preview: installation is blocked.
english.WelcomeTitle=More room on your desktop.
english.WelcomeText=Lots of shortcuts. One bubble.%n%nDesktopBubbles brings app folders to your Windows desktop.%n%nSetup installs the app for your user account only, without admin rights. It adds a desktop icon and a Start menu entry; you can untick either on the next pages.
english.DataTitle=Your setup stays as it is.
english.DataDesc=Program and personal data
english.DataExisting=Existing groups and settings found. They are kept during the update.
english.DataNew=No groups are stored in this location yet. Other portable folders are not merged automatically.
english.DataProgram=Program:
english.DataFolder=Your groups, settings and backed-up shortcuts:
english.DataBackup=Before an update, this data folder is copied in full and verified; the newest 5 backups are kept. Uninstalling removes the program files but keeps your data and backups.
english.ReadyProgram=Program:
english.ReadyData=Existing data is kept. A verified backup is made before an update.
english.FixedFolder=This installer always uses the fixed per-user program folder. A different target was not applied.
english.CloseAppFirst=Please quit DesktopBubbles from the tray menu → Quit and try again. The program file must be writable.
english.StillRunning=DesktopBubbles is still running. The installation was cancelled.
english.CloseAppUninstall=Please quit DesktopBubbles from the tray menu → Quit and start the uninstall again.
english.PathCheckFailed=The program path cannot be checked.
english.BackupFolderFailed=The backup folder cannot be created.
english.BackupLink=The data folder contains a file system link. Please back up the data manually before updating.
english.BackupCopyFailed=A data file cannot be backed up: %1
english.BackupUnconfirmed=The data backup could not be confirmed.
english.BackupChanged=The data changed during the backup.
english.BackupDataLink=The data folder is a file system link.
english.BackupExists=This backup folder already exists. Please wait a moment and try again.

[Tasks]
; Both on for quick setup; an update keeps an icon the user deleted deleted (see CurPageChanged).
Name: desktopicon; Description: {cm:DesktopIcon}
Name: startmenu; Description: {cm:StartMenuEntry}

#if PreviewOnly != "1"
[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Excludes: "data\*"; Flags: ignoreversion recursesubdirs createallsubdirs; Check: NotPreview

[Icons]
#if TestBuild == "1"
Name: "{#TestRoot}\StartMenu\DesktopBubbles"; Filename: "{app}\DesktopBubbles.exe"; WorkingDir: "{app}"; Tasks: startmenu; Check: NotPreview
Name: "{#TestRoot}\Desktop\DesktopBubbles"; Filename: "{app}\DesktopBubbles.exe"; WorkingDir: "{app}"; Tasks: desktopicon; Check: NotPreview
#else
Name: "{userprograms}\DesktopBubbles"; Filename: "{app}\DesktopBubbles.exe"; WorkingDir: "{app}"; Tasks: startmenu; Check: NotPreview
Name: "{userdesktop}\DesktopBubbles"; Filename: "{app}\DesktopBubbles.exe"; WorkingDir: "{app}"; Tasks: desktopicon; Check: NotPreview
#endif

[Run]
Filename: "{app}\DesktopBubbles.exe"; Description: {cm:OpenApp}; Flags: nowait postinstall skipifsilent; Check: NotPreview
#endif

[Code]
var
  WelcomePage: TOutputMsgWizardPage;
  DataPage: TOutputMsgWizardPage;
  PreviewLabel: TNewStaticText;
  ReportLink: TNewStaticText;
  TasksChecked: Boolean;
  BackupDirectory: String;
  BackupMade: Boolean;

function FileAttributes(const FileName: String): LongWord;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function OpenProgramFile(const FileName: String; Access, Sharing, Security, Disposition, Flags, Template: LongWord): LongWord;
  external 'CreateFileW@kernel32.dll stdcall';
function CloseProgramFile(Handle: LongWord): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

function MapInvariantCase(const LocaleName: String; Flags: LongWord; const Source: String;
  SourceLength: Integer; Destination: String; DestinationLength: Integer;
  VersionInfo, Reserved, SortHandle: LongWord): Integer;
  external 'LCMapStringEx@kernel32.dll stdcall';

function InvariantUpper(const Source: String): String;
var Needed: Integer;
begin
  { Inno Uppercase handles ASCII only; match the app's Unicode path hashing. }
  Result := '';
  Needed := MapInvariantCase('', $200, Source, Length(Source), Result, 0, 0, 0, 0);
  if Needed <= 0 then RaiseException(CustomMessage('PathCheckFailed'));
  SetLength(Result, Needed);
  if MapInvariantCase('', $200, Source, Length(Source), Result, Needed, 0, 0, 0) = 0 then
    RaiseException(CustomMessage('PathCheckFailed'));
end;

function IsPreview: Boolean;
begin
  Result := {#PreviewOnly} = 1;
end;

function NotPreview: Boolean;
begin
  Result := not IsPreview;
end;

function InstallDirectory: String;
begin
#if TestBuild == "1"
  Result := '{#TestRoot}\Program';
#else
  Result := ExpandConstant('{localappdata}\Programs\DesktopBubbles');
#endif
end;

function BackupRoot: String;
begin
#if TestBuild == "1"
  Result := '{#TestRoot}\Backups';
#else
  Result := ExpandConstant('{localappdata}\DesktopBubbles\InstallerBackups');
#endif
end;

function AppRunning: Boolean;
var Hash, ProgramFile: String; Handle: LongWord;
begin
  Hash := Uppercase(GetSHA256OfString(Utf8Encode(InvariantUpper(InstallDirectory + '\data'))));
  Result := CheckForMutexes('Local\DesktopBubbles-' + Copy(Hash, 1, 16));
  { Also protect the executable when it was launched with a different --data-dir.
    OPEN_EXISTING requests write access but never writes or truncates the file. }
  ProgramFile := InstallDirectory + '\DesktopBubbles.exe';
  if not Result and FileExists(ProgramFile) then
  begin
    Handle := OpenProgramFile(ProgramFile, $40000000, 7, 0, 3, 0, 0);
    Result := Handle = $FFFFFFFF;
    if not Result then CloseProgramFile(Handle);
  end;
end;

procedure CopyDataTree(const Source, Destination: String; var Count: Integer);
var Entry: TFindRec; FromPath, ToPath: String;
begin
  if not ForceDirectories(Destination) then RaiseException(CustomMessage('BackupFolderFailed'));
  if FindFirst(Source + '\*', Entry) then
  try
    repeat
      if (Entry.Name <> '.') and (Entry.Name <> '..') then
      begin
        FromPath := Source + '\' + Entry.Name; ToPath := Destination + '\' + Entry.Name;
        if (Entry.Attributes and $400) <> 0 then RaiseException(CustomMessage('BackupLink'));
        if (Entry.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then CopyDataTree(FromPath, ToPath, Count)
        else begin
          if not FileCopy(FromPath, ToPath, True) then RaiseException(FmtMessage(CustomMessage('BackupCopyFailed'), [Entry.Name]));
          if GetSHA256OfFile(FromPath) <> GetSHA256OfFile(ToPath) then RaiseException(CustomMessage('BackupUnconfirmed'));
          Count := Count + 1;
        end;
      end;
    until not FindNext(Entry);
  finally FindClose(Entry); end;
end;

procedure VerifyDataTree(const Source, Destination: String; var Count: Integer);
var Entry: TFindRec; FromPath, ToPath: String;
begin
  if FindFirst(Source + '\*', Entry) then
  try
    repeat
      if (Entry.Name <> '.') and (Entry.Name <> '..') then
      begin
        FromPath := Source + '\' + Entry.Name; ToPath := Destination + '\' + Entry.Name;
        if (Entry.Attributes and $400) <> 0 then RaiseException(CustomMessage('BackupChanged'));
        if (Entry.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then VerifyDataTree(FromPath, ToPath, Count)
        else begin
          if not FileExists(ToPath) then RaiseException(CustomMessage('BackupChanged'));
          if GetSHA256OfFile(FromPath) <> GetSHA256OfFile(ToPath) then RaiseException(CustomMessage('BackupChanged'));
          Count := Count + 1;
        end;
      end;
    until not FindNext(Entry);
  finally FindClose(Entry); end;
end;

procedure OpenIssues(Sender: TObject);
var Code: Integer;
begin
  ShellExec('open', 'https://github.com/Hendrik4K/DesktopBubbles/issues/new', '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure InitializeWizard;
var Intro: String; Gap: Integer;
begin
  Intro := CustomMessage('WelcomeText');
  if IsPreview then Intro := CustomMessage('PreviewIntro') + #13#10#13#10 + Intro;
  WelcomePage := CreateOutputMsgPage(wpWelcome, CustomMessage('WelcomeTitle'), 'DesktopBubbles ' + '{#AppVersion}', Intro);
  DataPage := CreateOutputMsgPage(wpSelectTasks, CustomMessage('DataTitle'), CustomMessage('DataDesc'), '');
  { The text is filled in later, so the label gets the whole page instead of sizing to an empty caption. }
  DataPage.MsgLabel.AutoSize := False;
  DataPage.MsgLabel.WordWrap := True;
  DataPage.MsgLabel.Height := DataPage.SurfaceHeight - DataPage.MsgLabel.Top;
  { Close sits alone at the bottom left; Back and Next move to the right edge together. }
  Gap := WizardForm.NextButton.Left - WizardForm.BackButton.Left;
  WizardForm.NextButton.Left := WizardForm.CancelButton.Left;
  WizardForm.BackButton.Left := WizardForm.NextButton.Left - Gap;
  WizardForm.CancelButton.Left := ScaleX(16);
  WizardForm.CancelButton.Anchors := [akLeft, akBottom];
  { Summaries wrap instead of scrolling sideways. }
  WizardForm.ReadyMemo.WordWrap := True;
  WizardForm.ReadyMemo.ScrollBars := ssVertical;
  ReportLink := TNewStaticText.Create(WizardForm);
  ReportLink.Parent := WizardForm.FinishedPage;
  ReportLink.Caption := CustomMessage('ReportProblem');
  ReportLink.Cursor := crHand; ReportLink.Font.Style := [fsUnderline]; ReportLink.Font.Color := clHotLight;
  ReportLink.Left := WizardForm.RunList.Left; ReportLink.Top := WizardForm.FinishedPage.Height - ScaleY(36);
  ReportLink.Anchors := [akLeft, akBottom];
  ReportLink.OnClick := @OpenIssues;
  if IsPreview then
  begin
    WizardForm.Caption := CustomMessage('PreviewCaption');
    WizardForm.CancelButton.Caption := CustomMessage('PreviewClose');
    PreviewLabel := TNewStaticText.Create(WizardForm);
    PreviewLabel.Parent := WizardForm;
    PreviewLabel.Left := WizardForm.CancelButton.Left + WizardForm.CancelButton.Width + ScaleX(14);
    PreviewLabel.Top := WizardForm.NextButton.Top + ScaleY(6);
    PreviewLabel.Width := WizardForm.BackButton.Left - PreviewLabel.Left - ScaleX(8); PreviewLabel.Height := ScaleY(20);
    PreviewLabel.Anchors := [akLeft, akBottom];
    PreviewLabel.Caption := CustomMessage('PreviewLabel'); PreviewLabel.Font.Style := [fsBold];
  end;
end;

function InstalledBefore: Boolean;
begin
  Result := FileExists(InstallDirectory + '\DesktopBubbles.exe');
end;

procedure CurPageChanged(CurPageID: Integer);
var Existing: String;
begin
  if IsPreview then WizardForm.CancelButton.Caption := CustomMessage('PreviewClose');
  { On an update, an icon the user deleted stays deleted unless it is ticked again here. }
  if (CurPageID = wpSelectTasks) and not TasksChecked then
  begin
    TasksChecked := True;
#if TestBuild != "1"
    if InstalledBefore and not FileExists(ExpandConstant('{userdesktop}\DesktopBubbles.lnk')) then WizardSelectTasks('!desktopicon');
    if InstalledBefore and not FileExists(ExpandConstant('{userprograms}\DesktopBubbles.lnk')) then WizardSelectTasks('!startmenu');
#endif
  end;
  if CurPageID = DataPage.ID then
  begin
    if FileExists(InstallDirectory + '\data\groups.json') then Existing := CustomMessage('DataExisting')
    else Existing := CustomMessage('DataNew');
    DataPage.MsgLabel.Caption := Existing + #13#10#13#10 + CustomMessage('DataProgram') + #13#10 + InstallDirectory + #13#10#13#10 +
      CustomMessage('DataFolder') + #13#10 + InstallDirectory + '\data' + #13#10#13#10 + CustomMessage('DataBackup');
  end;
  if IsPreview and (CurPageID = wpReady) then WizardForm.NextButton.Caption := CustomMessage('PreviewDone');
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if IsPreview and (CurPageID = wpReady) then
  begin
    Log('PREVIEW_INSTALL_BLOCKED'); Result := False;
    if not WizardSilent then WizardForm.Close;
  end;
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  if IsPreview then Confirm := False;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if IsPreview then Result := CustomMessage('PreviewBlocked')
  else if CompareText(RemoveBackslash(ExpandConstant('{app}')), InstallDirectory) <> 0 then
    Result := CustomMessage('FixedFolder')
  else if AppRunning then Result := CustomMessage('CloseAppFirst');
end;

{ Keeps the newest five update backups; older ones go to the recycle bin, never deleted outright. }
procedure PruneBackups;
var Entry: TFindRec; Names: TStringList; I, Code: Integer; Folder: String;
begin
  Names := TStringList.Create;
  try
    if FindFirst(BackupRoot + '\*', Entry) then
    try
      repeat
        if ((Entry.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0) and ((Entry.Attributes and $400) = 0) and (Length(Entry.Name) = 15) and (Entry.Name[9] = '-') then Names.Add(Entry.Name);
      until not FindNext(Entry);
    finally FindClose(Entry); end;
    Names.Sort;
    for I := 0 to Names.Count - 6 do
    begin
      Folder := BackupRoot + '\' + Names[I];
      StringChangeEx(Folder, '''', '''''', True);
      if Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), '-NoProfile -NonInteractive -Command "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory(''' + Folder + ''', ''OnlyErrorDialogs'', ''SendToRecycleBin'')"', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0) then
        Log('DATA_BACKUP_RECYCLED: ' + Names[I])
      else Log('DATA_BACKUP_KEPT: ' + Names[I]);
    end;
  finally Names.Free; end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var Count, Verified: Integer; DataDirectory: String;
begin
  if CurStep = ssInstall then
  begin
    if IsPreview then RaiseException(CustomMessage('PreviewBlocked'));
    if AppRunning then RaiseException(CustomMessage('StillRunning'));
    DataDirectory := InstallDirectory + '\data';
    if DirExists(DataDirectory) and not BackupMade then
    begin
      if (FileAttributes(DataDirectory) and $400) <> 0 then RaiseException(CustomMessage('BackupDataLink'));
      BackupDirectory := BackupRoot + '\' + GetDateTimeString('yyyymmdd-hhnnss', '-', ':');
      if DirExists(BackupDirectory) then RaiseException(CustomMessage('BackupExists'));
      Count := 0; Verified := 0; CopyDataTree(DataDirectory, BackupDirectory, Count);
      VerifyDataTree(DataDirectory, BackupDirectory, Verified);
      if Count <> Verified then RaiseException(CustomMessage('BackupChanged'));
      BackupMade := True; Log('DATA_BACKUP_VERIFIED: ' + IntToStr(Count) + ' files at ' + BackupDirectory);
    end;
  end;
  if (CurStep = ssPostInstall) and BackupMade then PruneBackups;
end;

function InitializeUninstall: Boolean;
begin
  Result := not AppRunning;
  if not Result then MsgBox(CustomMessage('CloseAppUninstall'), mbInformation, MB_OK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var CurrentCommand, OwnCommand: String;
begin
#if TestBuild != "1" && PreviewOnly != "1"
  if CurUninstallStep = usUninstall then
  begin
    OwnCommand := '"' + InstallDirectory + '\DesktopBubbles.exe" --background --data-dir "' + InstallDirectory + '\data" --portable';
    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'DesktopBubbles', CurrentCommand) then
      if CompareText(CurrentCommand, OwnCommand) = 0 then
        RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'DesktopBubbles');
  end;
#endif
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := 'DesktopBubbles {#AppVersion}' + NewLine + NewLine + CustomMessage('ReadyProgram') + ' ' + InstallDirectory + NewLine + NewLine +
    CustomMessage('ReadyData') + NewLine + NewLine + MemoTasksInfo;
  if IsPreview then Result := CustomMessage('PreviewReady') + NewLine + NewLine + Result;
end;
