Unicode true
!include "MUI2.nsh"
!ifndef VER
!define VER "1.2.0"
!endif
Name "Bruma Studio v${VER}"
OutFile "..\1 - Instalador\Bruma-Studio-v${VER}-x64.exe"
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
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BrumaStudio"
Section
SetOutPath "$INSTDIR"
File "..\2 - Programa portatil\Bruma Studio.exe"
File "..\2 - Programa portatil\Bruma-MCP.exe"
File "..\2 - Programa portatil\Bruma-Chuva.exe"
File "..\2 - Programa portatil\Leia-me.txt"
SetOutPath "$INSTDIR\ffmpeg"
File "..\2 - Programa portatil\ffmpeg\ffmpeg.exe"
File "..\2 - Programa portatil\ffmpeg\LICENSE"
File "..\2 - Programa portatil\ffmpeg\README.txt"
SetOutPath "$INSTDIR"
WriteUninstaller "$INSTDIR\Desinstalar.exe"
CreateShortcut "$DESKTOP\Bruma Studio.lnk" "$INSTDIR\Bruma Studio.exe"
CreateShortcut "$SMPROGRAMS\Bruma Studio.lnk" "$INSTDIR\Bruma Studio.exe"
WriteRegStr HKCU "${KEY}" "DisplayName" "Bruma Studio"
WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VER}"
WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\Bruma Studio.exe"
WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
SectionEnd
Section "Uninstall"
Delete "$DESKTOP\Bruma Studio.lnk"
Delete "$SMPROGRAMS\Bruma Studio.lnk"
DeleteRegKey HKCU "${KEY}"
Delete "$INSTDIR\Bruma Studio.exe"
Delete "$INSTDIR\Bruma-MCP.exe"
Delete "$INSTDIR\Bruma-Chuva.exe"
Delete "$INSTDIR\Leia-me.txt"
Delete "$INSTDIR\ffmpeg\ffmpeg.exe"
Delete "$INSTDIR\ffmpeg\LICENSE"
Delete "$INSTDIR\ffmpeg\README.txt"
RMDir "$INSTDIR\ffmpeg"
Delete "$INSTDIR\Desinstalar.exe"
RMDir "$INSTDIR"
SectionEnd
