; Installs Groschen for the person who runs it, without administrator rights.
;
; Command line: /S (silent), --updated (an update: leave the shortcuts as the person has them), --force-run (start
; the app after a silent installation), /D=<folder>.
;
; Started by hand it shows the app's own setup window: .onInit unpacks the app next to the plugins and runs it with
; --setup. That window starts this installer again with /S and GROSCHEN_SETUP_PROGRESS=<file>, where the steps are
; written down for it, and GROSCHEN_SETUP_NO_DESKTOP=1 when no shortcut on the desktop is wanted. When the window
; cannot open, the plain page below does the work.
; Built by build.ps1, which defines VERSION, VERSION_QUAD, STAGE_DIR, OUT_FILE and ICON.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!define APP "Groschen"
!define EXE "Groschen.exe"
!define UNINSTALLER "Deinstallieren.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Groschen"
!define APP_KEY "Software\Groschen"
!define LINK_KEY "Software\Classes\groschen"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

Name "${APP}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Groschen"
InstallDirRegKey HKCU "${APP_KEY}" "InstallLocation"
BrandingText "${APP} ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION_QUAD}"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} Setup"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "${APP}"
VIAddVersionKey "LegalCopyright" "${APP}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "German"

Var updated
Var forceRun
; set: the setup window has started this installer
Var progressFile
Var noDesktop

; Tells the setup window which step begins. It knows these names.
!macro Step _step
  ${If} $progressFile != ""
    ClearErrors
    FileOpen $R8 "$progressFile" a
    ${IfNot} ${Errors}
      FileSeek $R8 0 END
      FileWrite $R8 "${_step}$\r$\n"
      FileClose $R8
    ${EndIf}
  ${EndIf}
!macroend
!define Step "!insertmacro Step"

; One installation at a time. Gives up when another one is at work.
Var mutex
!macro TakeMutex
  System::Call 'kernel32::CreateMutex(p 0, i 1, t "groschen-setup") p .r1 ?e'
  Pop $0
  StrCpy $mutex $1
  ${If} $0 == 183
    MessageBox MB_OK|MB_ICONEXCLAMATION "Die Installation von ${APP} läuft bereits." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}
!macroend

; The app's own window. Comes back only when that window could not open.
Function SetupWindow
  InitPluginsDir
  ; only the program, and by its full name: the working directory never becomes the folder NSIS removes at the end
  File "/oname=$PLUGINSDIR\${EXE}" "${STAGE_DIR}\${EXE}"
  ; the window only waits for the person, and an update of the app must not fail because of that: the silent installer
  ; it starts takes the mutex itself
  System::Call 'kernel32::CloseHandle(p $mutex)'
  ExecWait '"$PLUGINSDIR\${EXE}" --setup "$EXEPATH" "$INSTDIR" "${VERSION}"'
  ClearErrors
  ${If} ${FileExists} "$PLUGINSDIR\ui-opened"
    SetErrorLevel 0
    Quit
  ${EndIf}
  !insertmacro TakeMutex
FunctionEnd

Function .onInit
  SetShellVarContext current
  ReadEnvStr $progressFile "GROSCHEN_SETUP_PROGRESS"
  ReadEnvStr $noDesktop "GROSCHEN_SETUP_NO_DESKTOP"
  !insertmacro TakeMutex
  ${GetParameters} $R0
  StrCpy $updated "0"
  ClearErrors
  ${GetOptions} $R0 "--updated" $R1
  ${IfNot} ${Errors}
    StrCpy $updated "1"
  ${EndIf}
  StrCpy $forceRun "0"
  ClearErrors
  ${GetOptions} $R0 "--force-run" $R1
  ${IfNot} ${Errors}
    StrCpy $forceRun "1"
  ${EndIf}
  ; not under the window itself: it would open the next one
  ${IfNot} ${Silent}
  ${AndIf} $updated == "0"
  ${AndIf} $progressFile == ""
    Call SetupWindow
  ${EndIf}
FunctionEnd

; A running program cannot be opened for writing: waits until it has ended, which an updating one does at once.
!macro WaitForApp un
Function ${un}WaitForApp
  StrCpy $R5 0
  ${DoWhile} ${FileExists} "$INSTDIR\${EXE}"
    ClearErrors
    FileOpen $R6 "$INSTDIR\${EXE}" a
    ${IfNot} ${Errors}
      FileClose $R6
      ${Break}
    ${EndIf}
    IntOp $R5 $R5 + 1
    ${If} $R5 > 60
      ${If} ${Silent}
        SetErrorLevel 2
        Quit
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP} läuft noch. Bitte schließen und erneut versuchen." IDRETRY again
      SetErrorLevel 2
      Quit
      again:
      StrCpy $R5 0
    ${EndIf}
    Sleep 250
  ${Loop}
FunctionEnd
!macroend
!insertmacro WaitForApp ""
!insertmacro WaitForApp "un."

Section "Install"
  SetShellVarContext current
  ${Step} "wait"
  Call WaitForApp
  ${Step} "files"
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\Lizenzen"
  File /r "${STAGE_DIR}\*.*"
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"

  ${Step} "links"
  CreateShortCut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}"
  ${If} $updated == "0"
    ${If} $noDesktop == "1"
      ; the tick was taken off in the setup window, which also goes for a shortcut that was there
      Delete "$DESKTOP\${APP}.lnk"
    ${Else}
      CreateShortCut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}"
    ${EndIf}
  ${EndIf}

  WriteRegStr HKCU "${LINK_KEY}" "" "URL:Groschen"
  WriteRegStr HKCU "${LINK_KEY}" "URL Protocol" ""
  WriteRegStr HKCU "${LINK_KEY}\DefaultIcon" "" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "${LINK_KEY}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  WriteRegStr HKCU "${APP_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${Step} "done"
SectionEnd

Section "-Start"
  ; under the setup window the person opens the app there
  ${If} $progressFile == ""
    ${IfNot} ${Silent}
    ${OrIf} $forceRun == "1"
      Exec '"$INSTDIR\${EXE}"'
    ${EndIf}
  ${EndIf}
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Call un.WaitForApp
  SetOutPath "$TEMP"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\${UNINSTALLER}"
  RMDir /r "$INSTDIR\Lizenzen"
  ; only when nothing of somebody else is in it
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${LINK_KEY}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
  RMDir /r "$LOCALAPPDATA\Groschen\update"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Auch die Belege auf diesem Computer löschen? Auf dem Server bleiben sie. Noch nicht Übertragenes geht verloren." /SD IDNO IDNO keep
    RMDir /r "$LOCALAPPDATA\Groschen"
  keep:
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
