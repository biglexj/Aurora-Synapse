; ============================================================================
; BiglexModern.iss  -  Plantilla base de instaladores Inno Setup (Biglex)
; ----------------------------------------------------------------------------
; DISENO (aprobado): PANTALLA UNICA de entrada con presentacion, ubicacion de
; instalacion y un unico boton principal. Despues: progreso y pantalla de
; exito. En total 3 pantallas (sin licencia, sin grupo de programa, sin
; "listo para instalar").
;
; Requisitos: Inno Setup 6.6+ (WizardStyle=modern {#MyAppTheme}, estilos Win11).
; ISCC en esta maquina: D:\Proyectos\biglexj\Scripts\tools\InnoSetup\ISCC.exe
;
; USO: copiar este archivo, BiglexModernUI.iss, identity.iss y version.iss.
; <app>\packaging\windows\) y configurar identity.iss.
; Cada repositorio queda autocontenido: no referenciar la plantilla compartida.
;
; version.iss lo genera/actualiza el script de build con la version real:
;   #define MyAppVersion "1.2.3"
;
; Compilar:
;   & "D:\Proyectos\biglexj\Scripts\tools\InnoSetup\ISCC.exe" setup.iss
; ============================================================================

#include "version.iss"
#include "identity.iss"

[Setup]
; --- IDENTIDAD DE ACTUALIZACION: unica y estable por app -------------------
; Mantenerla para que una version nueva actualice la anterior y no cree una
; instalacion paralela. (Migracion desde MSI: ver MIGRATION.md)
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=Biglex
AppPublisherURL=https://biglexj.com
AppSupportURL=https://biglexj.com
DefaultDirName={localappdata}\Programs\{#MyAppDirectory}
DefaultGroupName={#MyAppName}
; --- Pantallas: solo la nuestra + progreso + exito --------------------------
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
OutputDir=..\..\release
OutputBaseFilename=Synapse-Setup-{#MyAppVersion}
SetupIconFile={#MyAppIcon}
UninstallDisplayIcon={app}\{#MyAppExe}
UninstallDisplayName={#MyAppName}
Compression=lzma2/max
SolidCompression=yes
ShowLanguageDialog=no
; --- Identidad visual moderna + tema claro/oscuro automatico (IS 6.6+) ---
WizardStyle=modern {#MyAppTheme}
#if MyAppTheme == "dark"
WizardBackColor=#15191C
WizardImageBackColor=#15191C
#else
WizardBackColor=#F7F9FA
WizardImageBackColor=clWhite
#endif
WizardBackColorDynamicDark=#15191C
WizardImageBackColorDynamicDark=#15191C
; --- Instalacion por usuario (sin privilegios de administrador) -------------
; PrivilegesRequiredOverridesAllowed se deja vacio a proposito: abrir el
; dialogo "Seleccion del Modo de Instalacion" anade una pantalla extra.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; --- Comportamiento --------------------------------------------------------
CloseApplications=yes
RestartApplications=no
SetupLogging=yes
VersionInfoDescription={#MyAppName} instalador
VersionInfoProductName={#MyAppName}
VersionInfoCompany=Biglex
; Sin esta directiva los recursos FILEVERSION/PRODUCTVERSION del instalador
; quedan a 0.0.0.0 y "File version" aparece vacio en el explorador de Windows.
VersionInfoVersion={#MyAppVersion}.0

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Messages]
spanish.FinishedHeadingLabel=Instalación completada
spanish.FinishedLabel={#MyAppName} se instaló correctamente.
spanish.FinishedLabelNoIcons={#MyAppName} se instaló correctamente.
spanish.ClickFinish=Pulsa Finalizar para cerrar el instalador.

[CustomMessages]
spanish.RunApp=Ejecutar {#MyAppName}

[InstallDelete]
Type: files; Name: "{app}\aurora-synapse.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Aurora Synapse"; Flags: deletevalue

[Files]
; Extraído explícitamente por la UI; al principio para evitar descomprimir payload solid.
Source: "{#MyAppIcon}"; Flags: dontcopy
; Payload real: el ejecutable nativo compilado por cargo build --release (Rust + GPUI).
Source: "..\..\target\release\synapse.exe"; DestDir: "{app}"; Flags: ignoreversion
; Script instalador del cable virtual dedicado "Synapse" / "Synapse Microphone".
Source: "..\..\scripts\driver\install-synapse-audio.ps1"; DestDir: "{app}\driver"; Flags: ignoreversion
Source: "..\..\scripts\driver\Instalar-Synapse-Audio.bat"; DestDir: "{app}\driver"; Flags: ignoreversion
; Monitor virtual offline firmado (IddCx / MttVDD) para operar sin monitor físico ni internet.
Source: "..\..\scripts\driver\install-synapse-display.ps1"; DestDir: "{app}\driver"; Flags: ignoreversion
Source: "..\..\scripts\driver\Instalar-Synapse-Monitor.bat"; DestDir: "{app}\driver"; Flags: ignoreversion
Source: "..\..\scripts\driver\vdd\*"; DestDir: "{app}\driver\vdd"; Flags: ignoreversion recursesubdirs createallsubdirs
; Script instalador del filtro ligero de cámara virtual para usar el móvil como webcam del PC.
Source: "..\..\scripts\driver\install-synapse-webcam.ps1"; DestDir: "{app}\driver"; Flags: ignoreversion
; Servicio opcional de Windows para ver y desbloquear la pantalla de inicio de sesión antes del login.
Source: "..\..\scripts\driver\install-synapse-prelogin.ps1"; DestDir: "{app}\driver"; Flags: ignoreversion

#ifndef MyTemplatePreview
[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"
; Acceso directo de escritorio opcional: definirlo por app sin añadir páginas.

[Run]
; Lanza la app via el shell del escritorio: heredar el contexto del instalador
; hace que el proceso falle con 0xc00004bc. explorer.exe vive en {win}, no en {sys}.
Filename: "{win}\explorer.exe"; Parameters: """{app}\{#MyAppExe}"""; Description: "{cm:RunApp}"; Flags: nowait postinstall skipifsilent
#endif

; Si ya hay eventos en la app, integrar estas llamadas sin borrar sus hooks.
#include "BiglexModernUI.iss"

[Code]
procedure InitializeWizard();
begin
  ModernInitialize;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  ModernPageChanged(CurPageID);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := ModernNextButtonClick(CurPageID);
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  ModernCancelButtonClick(CurPageID, Cancel, Confirm);
end;

