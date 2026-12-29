Unicode true
!include "MUI2.nsh"
!ifndef VER
!define VER "3.18.0"
!endif
Name "Bruma Studio v${VER}"
OutFile "out\1 - Instalador\Bruma-Studio-v${VER}-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Bruma Studio"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "src-tauri\icons\icon.ico"
UninstallIcon "src-tauri\icons\icon.ico"
VIProductVersion "${VER}.0"
VIAddVersionKey "ProductName" "Bruma Studio"
VIAddVersionKey "FileDescription" "Instalador do Bruma Studio"
VIAddVersionKey "FileVersion" "${VER}"
VIAddVersionKey "LegalCopyright" "Bruma Studio"
!define MUI_ICON "src-tauri\icons\icon.ico"
!define MUI_UNICON "src-tauri\icons\icon.ico"
!insertmacro MUI_PAGE_WELCOME
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "WordFunc.nsh"
!include "FileFunc.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BrumaStudio"
Var PriorVersion
Var RemoveOld
Var RemoveBox
Function .onInit
  StrCpy $RemoveOld 0
  ReadRegStr $PriorVersion HKCU "${KEY}" "DisplayVersion"
  ${If} $PriorVersion != ""
  ${AndIf} ${FileExists} "$INSTDIR\Desinstalar.exe"
    ${VersionCompare} "$PriorVersion" "${VER}" $0
    ${If} $0 == 2
      StrCpy $RemoveOld 1
    ${EndIf}
  ${EndIf}
FunctionEnd
Function UpgradePage
  ${If} $PriorVersion == ""
    Abort
  ${EndIf}
  ${VersionCompare} "$PriorVersion" "${VER}" $0
  ${If} $0 != 2
    Abort
  ${EndIf}
  IfFileExists "$INSTDIR\Desinstalar.exe" +2 0
  Abort
  !insertmacro MUI_HEADER_TEXT "Atualizar o Bruma Studio" "Versão instalada v$PriorVersion · Nova versão v${VER}"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 3u 100% 30u "Feche o Studio e o Encoder. O servidor MCP pode ficar aberto. A atualização usa a mesma pasta e preserva Dados-v1, os projetos e o acervo."
  Pop $0
  ${NSD_CreateCheckbox} 0 42u 100% 20u "Desinstalar a versão v$PriorVersion antes de instalar a v${VER}"
  Pop $RemoveBox
  ${NSD_SetState} $RemoveBox $RemoveOld
  ${NSD_CreateLabel} 0 70u 100% 40u "Desmarque para só atualizar os arquivos. As versões portáteis não serão alteradas."
  Pop $0
  nsDialogs::Show
FunctionEnd
Function UpgradeLeave
  ${NSD_GetState} $RemoveBox $RemoveOld
FunctionEnd
Page custom UpgradePage UpgradeLeave
!macro CheckClosed EXE
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${EXE}",i 0x40000000,i 0,p 0,i 3,i 0,p 0)p.r1'
    ${If} $1 == -1
      MessageBox MB_ICONSTOP "Feche ${EXE} antes de desinstalar a versão anterior."
      Abort
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r1)'
  ${EndIf}
!macroend
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"
Section
SetOutPath "$TEMP"
!insertmacro CheckClosed "Bruma Encoder.exe"
!insertmacro CheckClosed "Bruma Studio.exe"
!insertmacro CheckClosed "Bruma-Chuva.exe"
; Claude e Codex mantêm o MCP aberto. O Windows deixa renomear um programa em uso: a cópia sai na próxima instalação.
Delete "$INSTDIR\Bruma-MCP.*-em-uso.exe"
${If} ${FileExists} "$INSTDIR\Bruma-MCP.exe"
  System::Call 'kernel32::GetTickCount()i.r1'
  ClearErrors
  Rename "$INSTDIR\Bruma-MCP.exe" "$INSTDIR\Bruma-MCP.$1-em-uso.exe"
  ${If} ${Errors}
    MessageBox MB_ICONSTOP "Feche o Claude, o Codex e o servidor MCP do Bruma e tente novamente."
    Abort
  ${EndIf}
${EndIf}
${If} $RemoveOld == 1
  ClearErrors
  ExecWait '"$INSTDIR\Desinstalar.exe" /S _?=$INSTDIR' $0
  ${If} ${Errors}
  ${OrIf} $0 != 0
    MessageBox MB_ICONSTOP "Não foi possível desinstalar a versão anterior. Feche o Bruma e tente novamente."
    Abort
  ${EndIf}
${EndIf}
SetOutPath "$INSTDIR"
File "out\2 - Programa portatil\Bruma Studio.exe"
File "out\2 - Programa portatil\Bruma Encoder.exe"
File "out\2 - Programa portatil\Bruma-MCP.exe"
File "out\2 - Programa portatil\Bruma-Chuva.exe"
File "out\2 - Programa portatil\Leia-me.txt"
File "out\2 - Programa portatil\bruma-agente.json"
Delete "$INSTDIR\Bruma-MCP.*-em-uso.exe"
SetOutPath "$INSTDIR\ffmpeg"
File "out\2 - Programa portatil\ffmpeg\ffmpeg.exe"
File "out\2 - Programa portatil\ffmpeg\LICENSE"
File "out\2 - Programa portatil\ffmpeg\README.txt"
SetOutPath "$INSTDIR"
ClearErrors
${GetParameters} $0
${GetOptions} $0 "/PORTABLE" $1
${IfNot} ${Errors}
  Return
${EndIf}
WriteUninstaller "$INSTDIR\Desinstalar.exe"
Delete "$DESKTOP\Bruma Studio.lnk"
Delete "$SMPROGRAMS\Bruma Studio.lnk"
ReadRegStr $2 HKCU "${KEY}" "ShortcutVersion"
${If} $2 != ""
  StrCpy $3 0
  checkDigit:
    StrCpy $4 $2 1 $3
    StrCmp $4 "" validVersion
    StrCmp $4 "." nextDigit
    StrCmp $4 "0" nextDigit
    IntCmp $4 0 invalidVersion invalidVersion nextDigit
  nextDigit:
    IntOp $3 $3 + 1
    Goto checkDigit
  validVersion:
    Delete "$DESKTOP\Bruma Studio v$2.lnk"
    Delete "$SMPROGRAMS\Bruma Studio v$2.lnk"
  invalidVersion:
${EndIf}
; Os atalhos antigos da IA local são iguais entre si: fica um só, sem versão no nome.
!macro IaShortcut DIR V
  ${If} ${FileExists} "${DIR}\Bruma Studio + IA local.lnk"
    Delete "${DIR}\Bruma Studio v${V} + IA local.lnk"
  ${Else}
    Rename "${DIR}\Bruma Studio v${V} + IA local.lnk" "${DIR}\Bruma Studio + IA local.lnk"
  ${EndIf}
!macroend
!macro IaShortcuts DIR
  !insertmacro IaShortcut "${DIR}" "3.7.0"
  !insertmacro IaShortcut "${DIR}" "3.6.0"
  !insertmacro IaShortcut "${DIR}" "3.5.0"
  !insertmacro IaShortcut "${DIR}" "3.4.0"
  !insertmacro IaShortcut "${DIR}" "3.2.0"
  !insertmacro IaShortcut "${DIR}" "3.0.0"
!macroend
!insertmacro IaShortcuts "$DESKTOP"
!insertmacro IaShortcuts "$SMPROGRAMS"
WriteRegStr HKCU "${KEY}" "ShortcutVersion" "${VER}"
CreateShortcut "$DESKTOP\Bruma Studio v${VER}.lnk" "$INSTDIR\Bruma Studio.exe"
CreateShortcut "$SMPROGRAMS\Bruma Studio v${VER}.lnk" "$INSTDIR\Bruma Studio.exe"
CreateShortcut "$SMPROGRAMS\Bruma Encoder.lnk" "$INSTDIR\Bruma Encoder.exe"
WriteRegStr HKCU "${KEY}" "DisplayName" "Bruma Studio v${VER}"
WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VER}"
WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\Bruma Studio.exe"
WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
SectionEnd
Section "Uninstall"
!insertmacro CheckClosed "Bruma Encoder.exe"
Delete "$SMPROGRAMS\Bruma Encoder.lnk"
Delete "$INSTDIR\Bruma Encoder.exe"
Delete "$DESKTOP\Bruma Studio v${VER}.lnk"
Delete "$SMPROGRAMS\Bruma Studio v${VER}.lnk"
DeleteRegKey HKCU "${KEY}"
Delete "$INSTDIR\Bruma Studio.exe"
Delete "$INSTDIR\Bruma-MCP.exe"
Delete "$INSTDIR\Bruma-MCP.*-em-uso.exe"
Delete "$INSTDIR\Bruma-Chuva.exe"
Delete "$INSTDIR\Leia-me.txt"
Delete "$INSTDIR\bruma-agente.json"
Delete "$INSTDIR\ffmpeg\ffmpeg.exe"
Delete "$INSTDIR\ffmpeg\LICENSE"
Delete "$INSTDIR\ffmpeg\README.txt"
RMDir "$INSTDIR\ffmpeg"
Delete "$INSTDIR\Desinstalar.exe"
RMDir "$INSTDIR"
SectionEnd


