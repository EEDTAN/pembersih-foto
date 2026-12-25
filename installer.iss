; Installer Pembersih Foto. Dibuat oleh bangun.py, jangan dijalankan langsung.
#define Nama "Pembersih Foto"

[Setup]
AppId={{B7F0C6E4-52B1-4C0E-9A6D-1D8E3F47A2C5}
AppName={#Nama}
AppVersion={#Versi}
AppPublisher=EEDTAN
AppPublisherURL=https://github.com/EEDTAN/pembersih-foto
AppSupportURL=https://github.com/EEDTAN/pembersih-foto/issues
DefaultDirName={autopf}\{#Nama}
DisableProgramGroupPage=yes
; dipasang untuk pengguna ini saja, tanpa perlu izin administrator
PrivilegesRequired=lowest
OutputDir={#Keluar}
OutputBaseFilename=PembersihFoto-{#Versi}-Setup
SetupIconFile=ikon.ico
UninstallDisplayIcon={app}\PembersihFoto.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Sumber}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Nama}"; Filename: "{app}\PembersihFoto.exe"
Name: "{autodesktop}\{#Nama}"; Filename: "{app}\PembersihFoto.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\PembersihFoto.exe"; Description: "{cm:LaunchProgram,{#Nama}}"; Flags: nowait postinstall skipifsilent
; pembaruan otomatis memasang dengan /SILENT, lalu aplikasinya dibuka lagi
Filename: "{app}\PembersihFoto.exe"; Flags: nowait; Check: WizardSilent
