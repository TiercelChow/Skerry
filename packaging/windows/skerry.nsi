; Skerry Windows Installer (NSIS Modern UI 2)
; Per-user installation into %LOCALAPPDATA%\Skerry (no admin elevation required).

!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "1.0.1"
!endif
!ifndef BINARY_PATH
  !define BINARY_PATH "..\..\backend\target\x86_64-pc-windows-gnu\release\skerry-desktop.exe"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\assets\skerry.ico"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\..\dist\Skerry-${VERSION}-windows-x64-setup.exe"
!endif

Name "Skerry ${VERSION}"
OutFile "${OUT_FILE}"
Unicode True
InstallDir "$LOCALAPPDATA\Skerry"
InstallDirRegKey HKCU "Software\Skerry" "InstallDir"
RequestExecutionLevel user

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Skerry.exe"
!define MUI_FINISHPAGE_RUN_TEXT "安装完成后立即启动 Skerry（常驻右下角托盘）"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "Skerry" SecMain
  SectionIn RO

  ; Stop any running Skerry tray process before replacing the binary
  nsExec::ExecToStack 'taskkill /F /IM Skerry.exe'
  Pop $0
  Pop $1
  Sleep 400

  SetOutPath "$INSTDIR"
  File "/oname=Skerry.exe" "${BINARY_PATH}"

  ; Start Menu & Desktop shortcuts
  CreateDirectory "$SMPROGRAMS\Skerry"
  CreateShortcut "$SMPROGRAMS\Skerry\Skerry.lnk" "$INSTDIR\Skerry.exe" "" "$INSTDIR\Skerry.exe" 0
  CreateShortcut "$SMPROGRAMS\Skerry\卸载 Skerry.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Skerry.lnk" "$INSTDIR\Skerry.exe" "" "$INSTDIR\Skerry.exe" 0

  ; Uninstall registry entry (Add/Remove Programs)
  WriteRegStr HKCU "Software\Skerry" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "DisplayName" "Skerry"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "Publisher" "TiercelChow"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "URLInfoAbout" "https://tiercelchow.github.io/Skerry/"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "HelpLink" "https://tiercelchow.github.io/Skerry/manual/"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "DisplayIcon" "$INSTDIR\Skerry.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry" "NoRepair" 1

  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  nsExec::ExecToStack 'taskkill /F /IM Skerry.exe'
  Pop $0
  Pop $1
  Sleep 400

  Delete "$DESKTOP\Skerry.lnk"
  Delete "$SMPROGRAMS\Skerry\Skerry.lnk"
  Delete "$SMPROGRAMS\Skerry\卸载 Skerry.lnk"
  RMDir "$SMPROGRAMS\Skerry"

  Delete "$INSTDIR\Skerry.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Skerry"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Skerry"
  DeleteRegKey HKCU "Software\Skerry"
SectionEnd
