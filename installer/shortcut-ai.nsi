; Shortcut AI native installer (per-user, no admin required).
; Build from the repository root:
;   makensis /DVERSION=2.0.0 installer\shortcut-ai.nsi

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "2.0.0"
!endif
!ifndef SOURCE_EXE
  !define SOURCE_EXE "..\target\release\shortcut-ai.exe"
!endif

!define APP_NAME "Shortcut AI"
!define APP_EXE "shortcut-ai.exe"
!define APP_ID "app.shortcutai.desktop"
!define REG_KEY "Software\Shortcut AI"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_ID}"

Name "${APP_NAME}"
OutFile "..\dist\Shortcut.AI_${VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\Shortcut AI"
InstallDirRegKey HKCU "${REG_KEY}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=1033 "FileDescription" "${APP_NAME} installer"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Shortcut AI - GPL-3.0-or-later"

!define MUI_ABORTWARNING
!define MUI_ICON "..\apps\desktop\icons\icon.ico"
!define MUI_UNICON "..\apps\desktop\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Jalankan ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Shortcut AI" SecMain
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  SetOverwrite on

  ; Let a running instance release the executable before it is replaced.
  nsExec::Exec 'taskkill /IM ${APP_EXE} /F'

  File "${SOURCE_EXE}"
  File "..\LICENSE"
  File "..\THIRD_PARTY_NOTICES.md"

  ; Remove the pre-1.0 executable name if present.
  Delete "$INSTDIR\rightclick-ai.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\Shortcut AI"
  CreateShortcut "$SMPROGRAMS\Shortcut AI\Shortcut AI.lnk" "$INSTDIR\${APP_EXE}"

  ; Drop the old Tauri-bundle uninstall entry if it exists.
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Shortcut AI"

  WriteRegStr HKCU "${REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Desktop shortcut" SecDesktop
  SetShellVarContext current
  CreateShortcut "$DESKTOP\Shortcut AI.lnk" "$INSTDIR\${APP_EXE}"
SectionEnd

Section "Uninstall"
  SetShellVarContext current

  ; Close the app if it is still running so the executable can be replaced.
  nsExec::Exec 'taskkill /IM ${APP_EXE} /F'
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ShortcutAI"

  ; Personal data + API keys are kept unless the user confirms, or /PURGE is
  ; explicitly passed in silent mode.
  StrCpy $R1 "0"
  ${GetParameters} $R0
  ${GetOptions} $R0 "/PURGE" $R2
  IfErrors check_silent
    StrCpy $R1 "1"
    Goto purge_decision_done
  check_silent:
    IfSilent purge_decision_done
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Hapus juga pengaturan, riwayat, dan kunci API Shortcut AI?" IDNO purge_decision_done IDYES set_purge
  set_purge:
    StrCpy $R1 "1"
  purge_decision_done:
  ${If} $R1 == "1"
    ; Let the Rust helper remove credentials + the data directory safely.
    ExecWait '"$INSTDIR\${APP_EXE}" --uninstall-cleanup'
    ; Fallback cleanup if the executable was already removed.
    RMDir /r "$PROFILE\.shortcut-ai"
  ${EndIf}

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\rightclick-ai.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\Shortcut AI\Shortcut AI.lnk"
  RMDir "$SMPROGRAMS\Shortcut AI"
  Delete "$DESKTOP\Shortcut AI.lnk"

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${REG_KEY}"
  ; Clean up the legacy Tauri uninstall entry as well.
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Shortcut AI"

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
