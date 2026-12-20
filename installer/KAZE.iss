#define Version GetVersionNumbersString("..\target\release\kaze.exe")
#define DisplayVersion GetStringFileInfo("..\target\release\kaze.exe", "ProductVersion")
[Setup]
AppId=KazenjiCompany.KAZE
AppName=KAZE
AppVersion={#DisplayVersion}
AppPublisher=Kazenji Company
VersionInfoVersion={#Version}
VersionInfoCompany=Kazenji Company
DefaultDirName={localappdata}\Programs\KAZE
DefaultGroupName=KAZE
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\kaze.exe
WizardStyle=modern dark
WizardSmallImageFile=..\assets\kaze-64.png
WizardImageFile=welcome.png
WizardImageStretch=no
WizardImageBackColor=#1E1E1E
DisableWelcomePage=no
ShowLanguageDialog=yes
LanguageDetectionMethod=none
UsePreviousLanguage=no
Compression=lzma2
SolidCompression=yes
#ifndef TestOnly
OutputDir=..\dist
OutputBaseFilename=KAZE-Setup
#endif
CloseApplications=yes
RestartApplications=no
#ifdef TestOnly
Uninstallable=no
CreateUninstallRegKey=no
OutputDir=..\target
OutputBaseFilename=KAZE-test-setup
#else
ChangesAssociations=yes
#endif

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptBR"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Messages]
en.WelcomeLabel1=Welcome to KAZE
en.WelcomeLabel2=Let your ideas flow like the wind.%n%nThis wizard will install KAZE {#DisplayVersion} for your Windows account.%n%nKazenji Company
ptBR.WelcomeLabel1=Boas-vindas ao KAZE
ptBR.WelcomeLabel2=Deixe suas ideias fluírem como o vento.%n%nEste assistente instalará o KAZE {#DisplayVersion} para sua conta do Windows.%n%nKazenji Company

[CustomMessages]
en.Associate=Open .kaze files with KAZE
ptBR.Associate=Abrir arquivos .kaze com o KAZE
en.Launch=Launch KAZE
ptBR.Launch=Iniciar o KAZE

[Files]
Source: "..\target\release\kaze.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\OFL.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "en.txt"; DestDir: "{app}"; DestName: "kaze.installed"; Languages: en; Flags: ignoreversion
Source: "pt-BR.txt"; DestDir: "{app}"; DestName: "kaze.installed"; Languages: ptBR; Flags: ignoreversion

#ifndef TestOnly
[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
Name: "associate"; Description: "{cm:Associate}"

[Icons]
Name: "{userprograms}\KAZE"; Filename: "{app}\kaze.exe"
Name: "{userdesktop}\KAZE"; Filename: "{app}\kaze.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\.kaze"; ValueType: string; ValueData: "KAZE.Board"; Tasks: associate; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\KAZE.Board"; ValueType: string; ValueData: "KAZE"; Tasks: associate; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\KAZE.Board\DefaultIcon"; ValueType: string; ValueData: """{app}\kaze.exe"",0"; Tasks: associate
Root: HKCU; Subkey: "Software\Classes\KAZE.Board\shell\open\command"; ValueType: string; ValueData: """{app}\kaze.exe"" ""%1"""; Tasks: associate

[Run]
Filename: "{app}\kaze.exe"; Description: "{cm:Launch}"; Flags: nowait postinstall skipifsilent
#endif




