; Instalador de PdP HaxApp. Instala solo para el usuario actual, sin pedir permisos de administrador.
; Lo llama empaquetar.ps1, que da VERSION, ORIGEN (carpeta con los archivos) y SALIDA.
Unicode True
!include MUI2.nsh
!include FileFunc.nsh

!define NOMBRE "PdP HaxApp"
!define CLAVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\PdP HaxApp"

Name "${NOMBRE}"
OutFile "${SALIDA}"
InstallDir "$LOCALAPPDATA\Programs\${NOMBRE}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${NOMBRE} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=0 "ProductName" "${NOMBRE}"
VIAddVersionKey /LANG=0 "FileDescription" "${NOMBRE}"
VIAddVersionKey /LANG=0 "CompanyName" "Luih"
VIAddVersionKey /LANG=0 "LegalCopyright" "Cliente no oficial de HaxBall"
VIAddVersionKey /LANG=0 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "ProductVersion" "${VERSION}"

!define MUI_ICON "..\app\icono\icono.ico"
!define MUI_UNICON "..\app\icono\icono.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${NOMBRE}.exe"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(ESCRITORIO)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION Escritorio

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; El primero es el que sale si Windows está en otro idioma.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "PortugueseBR"

LangString ESCRITORIO ${LANG_ENGLISH} "Create a desktop shortcut"
LangString ESCRITORIO ${LANG_SPANISH} "Crear un acceso directo en el escritorio"
LangString ESCRITORIO ${LANG_PORTUGUESEBR} "Criar um atalho na área de trabalho"
LangString ABIERTO ${LANG_ENGLISH} "${NOMBRE} is open. Close it and try again."
LangString ABIERTO ${LANG_SPANISH} "${NOMBRE} está abierto. Ciérralo y vuelve a intentarlo."
LangString ABIERTO ${LANG_PORTUGUESEBR} "O ${NOMBRE} está aberto. Feche e tente de novo."

!macro Cerrado
  ; Con el programa abierto, Windows no deja escribir en su archivo.
  otra:
  IfFileExists "$INSTDIR\${NOMBRE}.exe" 0 sigue
  ClearErrors
  FileOpen $0 "$INSTDIR\${NOMBRE}.exe" a
  IfErrors 0 cierra
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(ABIERTO)" /SD IDCANCEL IDRETRY otra
  SetErrorLevel 2
  Quit
  cierra:
  FileClose $0
  sigue:
!macroend

Function Escritorio
  CreateShortcut "$DESKTOP\${NOMBRE}.lnk" "$INSTDIR\${NOMBRE}.exe"
FunctionEnd

Section
  !insertmacro Cerrado
  SetOutPath "$INSTDIR"
  File "${ORIGEN}\${NOMBRE}.exe"
  File "${ORIGEN}\README.txt"
  File "${ORIGEN}\LICENSES.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NOMBRE}.lnk" "$INSTDIR\${NOMBRE}.exe"
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegStr HKCU "${CLAVE}" "DisplayName" "${NOMBRE}"
  WriteRegStr HKCU "${CLAVE}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${CLAVE}" "DisplayIcon" "$INSTDIR\${NOMBRE}.exe"
  WriteRegStr HKCU "${CLAVE}" "Publisher" "Luih"
  WriteRegStr HKCU "${CLAVE}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CLAVE}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${CLAVE}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${CLAVE}" "EstimatedSize" $0
  WriteRegDWORD HKCU "${CLAVE}" "NoModify" 1
  WriteRegDWORD HKCU "${CLAVE}" "NoRepair" 1
SectionEnd

; Solo quita lo que puso el instalador. Los ajustes, las claves y las grabaciones se quedan.
Section Uninstall
  !insertmacro Cerrado
  Delete "$INSTDIR\${NOMBRE}.exe"
  Delete "$INSTDIR\${NOMBRE}.exe.viejo"
  Delete "$INSTDIR\${NOMBRE}.exe.nuevo"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\LICENSES.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NOMBRE}.lnk"
  Delete "$DESKTOP\${NOMBRE}.lnk"
  DeleteRegKey HKCU "${CLAVE}"
SectionEnd
