; Installer Pengelompok Foto. Dibuat oleh bangun.py, jangan dijalankan langsung.
; Butuh /DVersi=... /DVarian=CPU|GPU /DSumber=<folder berisi PengelompokFoto.exe + DLL> /DKeluar=<folder installer>

#define Nama "Pengelompok Foto"

[Setup]
; AppId sama untuk versi CPU dan GPU, jadi memasang yang satu menggantikan yang lain
AppId={{6C1B5E52-8E0B-4F5B-9B5C-3F2A7E0D9A41}
AppName={#Nama}
AppVersion={#Versi}
AppVerName={#Nama} {#Versi} ({#Varian})
AppPublisher=EEDTAN
AppPublisherURL=https://github.com/EEDTAN/pengelompok-wajah
AppSupportURL=https://github.com/EEDTAN/pengelompok-wajah/issues
DefaultDirName={autopf}\{#Nama}
DefaultGroupName={#Nama}
DisableProgramGroupPage=yes
; dipasang untuk pengguna ini saja, tanpa perlu izin administrator
PrivilegesRequired=lowest
OutputDir={#Keluar}
OutputBaseFilename=PengelompokFoto-{#Versi}-{#Varian}-Setup
SetupIconFile=ikon.ico
UninstallDisplayIcon={app}\PengelompokFoto.exe
Compression=lzma2/max
SolidCompression=yes
LZMANumBlockThreads=4
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Sumber}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[InstallDelete]
; sisa versi lain dibersihkan dulu: _internal = versi Python lama,
; nvidia + DLL onnxruntime = library GPU saat ganti ke CPU (dan sebaliknya)
Type: filesandordirs; Name: "{app}\_internal"
Type: filesandordirs; Name: "{app}\nvidia"
Type: files; Name: "{app}\onnxruntime*.dll"

[Icons]
Name: "{group}\{#Nama}"; Filename: "{app}\PengelompokFoto.exe"
Name: "{group}\{cm:UninstallProgram,{#Nama}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#Nama}"; Filename: "{app}\PengelompokFoto.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\PengelompokFoto.exe"; Description: "{cm:LaunchProgram,{#Nama}}"; Flags: nowait postinstall skipifsilent
; pembaruan otomatis memasang dengan /SILENT, lalu aplikasinya dibuka lagi
Filename: "{app}\PengelompokFoto.exe"; Flags: nowait; Check: WizardSilent
