; Lumen per-user NSIS installer (supports /S silent install and /D=dir for the in-app updater).
; IMPORTANT: never overwrite $INSTDIR in .onInit — the updater passes /D=<install-dir> and NSIS applies it.
Unicode True

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef SRC_DIR
  !define SRC_DIR "."
!endif
!ifndef OUT_FILE
  !define OUT_FILE "Lumen-setup.exe"
!endif

!include "MUI2.nsh"

Name "Lumen"
BrandingText "Lumen ${VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Lumen"
InstallDirRegKey HKCU "Software\Lumen" "InstallDir"
RequestExecutionLevel user
ShowInstDetails show
SetCompressor /SOLID lzma

!define MUI_ICON "${SRC_DIR}/Lumen.ico"
!define MUI_UNICON "${SRC_DIR}/Lumen.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; First language is the default UI language.
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  SetShellVarContext current
FunctionEnd

Section "Install" SecMain
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  SetOverwrite on

  File "${SRC_DIR}/Lumen.exe"
  File "${SRC_DIR}/lumen-logo.png"
  File "${SRC_DIR}/Lumen.ico"
  File "${SRC_DIR}/LICENSE"
  File "${SRC_DIR}/README.md"

  ; Installation marker read by src/updates/windows.rs (portable zip has no marker).
  FileOpen $0 "$INSTDIR\lumen-installation" w
  FileWrite $0 "nsis$\r$\n"
  FileClose $0

  WriteRegStr HKCU "Software\Lumen" "InstallDir" "$INSTDIR"

  CreateShortcut "$SMPROGRAMS\Lumen.lnk" "$INSTDIR\Lumen.exe" "" "$INSTDIR\Lumen.ico" 0
  CreateShortcut "$DESKTOP\Lumen.lnk" "$INSTDIR\Lumen.exe" "" "$INSTDIR\Lumen.ico" 0

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "DisplayName" "Lumen"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "Publisher" "Lumen"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "DisplayIcon" "$INSTDIR\Lumen.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen" "NoRepair" 1
SectionEnd

Function un.onInit
  SetShellVarContext current
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$INSTDIR\Lumen.exe"
  Delete "$INSTDIR\lumen-logo.png"
  Delete "$INSTDIR\Lumen.ico"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\lumen-installation"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\Lumen.lnk"
  Delete "$DESKTOP\Lumen.lnk"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen"
  DeleteRegKey HKCU "Software\Lumen"
SectionEnd
