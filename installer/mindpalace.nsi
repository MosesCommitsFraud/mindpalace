; Windows installer for the Rust build of Mindpalace (0.2.0+).
;
; It takes over the Electron installs (0.1.x, electron-builder one-click NSIS) in place:
; - same install dir (%LOCALAPPDATA%\Programs\mindpalace), same exe name (Mindpalace.exe),
; - same registry keys: electron-builder derives APP_GUID = UUID v5(appId "app.mindpalace.desktop",
;   electron-builder namespace) = e051c1ac-87a4-5396-b298-866c4f44232a and writes
;   HKCU\Software\<GUID> (InstallLocation, KeepShortcuts, ShortcutName) and
;   HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<GUID>,
; - an existing Electron install is removed with its own uninstaller exactly like electron-builder's
;   uninstallOldVersion does it (`/S /KEEP_APP_DATA --keep-shortcuts --updated _?=<dir>`), so
;   %APPDATA%\Mindpalace (settings), the user's data folder and the shortcuts (taskbar pins) stay.
; - command line like electron-builder's installer: /S (silent), --updated (an update: keep the user's
;   shortcut choices), --force-run (start the app after a silent install), /D=<dir>.
;
; - started by hand it shows the app's own setup window (crates/app/src/setup): .onInit unpacks the app to the
;   plugin folder and runs `Mindpalace.exe --setup`, which starts this installer again with /S and
;   MINDPALACE_SETUP_PROGRESS=<file> and follows the steps written there. If that window cannot open, the plain
;   progress page below does the job.
;
; Build: installer\build.ps1 (defines VERSION, STAGE_DIR, OUT_FILE, PLUGIN_DIR, CRT_DIR).

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION
  !error "VERSION is not defined (makensis /DVERSION=0.2.0)"
!endif
!ifndef STAGE_DIR
  !error "STAGE_DIR is not defined"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "Mindpalace-Setup-${VERSION}.exe"
!endif
!ifdef PLUGIN_DIR
  !addplugindir /x86-unicode "${PLUGIN_DIR}"
!endif

!define APP_NAME "Mindpalace"
!ifndef APP_ID
  !define APP_ID "app.mindpalace.desktop"
!endif
; overridable only for tests (installer	est.ps1), never for releases
!ifndef APP_GUID
  !define APP_GUID "e051c1ac-87a4-5396-b298-866c4f44232a"
!endif
!define APP_EXE "Mindpalace.exe"
!define UNINSTALLER "Uninstall Mindpalace.exe"
!define INSTALL_KEY "Software\${APP_GUID}"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_GUID}"
!ifndef SHORTCUT_NAME
  !define SHORTCUT_NAME "Mindpalace"
!endif

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

Name "${APP_NAME}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\mindpalace"
InstallDirRegKey HKCU "${INSTALL_KEY}" "InstallLocation"
BrandingText "${APP_NAME} ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION_QUAD}"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "${APP_NAME}"
VIAddVersionKey "LegalCopyright" "${APP_NAME}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
; one-click like electron-builder: only the progress page
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_INSTFILES
; Windows' language if it is one of these, otherwise the first; under the setup window the one chosen there
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "German"

LangString AlreadyRunning ${LANG_ENGLISH} "${APP_NAME} is already being installed."
LangString AlreadyRunning ${LANG_GERMAN} "Die Installation von ${APP_NAME} läuft bereits."
LangString StillRunning ${LANG_ENGLISH} "${APP_NAME} is still running. Please close it and try again."
LangString StillRunning ${LANG_GERMAN} "${APP_NAME} läuft noch. Bitte schließen und erneut versuchen."
LangString RemovingOld ${LANG_ENGLISH} "Removing the old version ..."
LangString RemovingOld ${LANG_GERMAN} "Entferne die bisherige Version ..."
LangString LoadingRuntime ${LANG_ENGLISH} "Downloading the Microsoft Visual C++ runtime ..."
LangString LoadingRuntime ${LANG_GERMAN} "Lade Microsoft Visual C++ Runtime ..."
LangString RuntimeResult ${LANG_ENGLISH} "Visual C++ runtime: result"
LangString RuntimeResult ${LANG_GERMAN} "Visual C++ Runtime: Ergebnis"
LangString About ${LANG_ENGLISH} "Capture thoughts, tasks and topics. Stays on your computer, written up by AI through Claude Code or Codex."
LangString About ${LANG_GERMAN} "Gedanken, Aufgaben und Themen erfassen – lokal, mit KI-Ausformulierung über Claude Code oder Codex."

Var isUpdated
Var forceRun
Var progressFile ; set = started by the setup window
Var noDesktop

; Tells the setup window which step begins (names: crates/app/src/setup/install.rs, `step`).
!macro Step _name
  ${If} $progressFile != ""
    FileOpen $R8 "$progressFile" a
    FileSeek $R8 0 END
    FileWrite $R8 "${_name}$\r$\n"
    FileClose $R8
  ${EndIf}
!macroend
!define Step "!insertmacro Step"

; The app's own setup window. Returns only if it could not open.
Function RunSetupWindow
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File /r /x mindpalace-tools "${STAGE_DIR}\*.*"
  ; the app needs the VC++ runtime, which a fresh Windows does not have yet
  !ifdef CRT_DIR
    File "${CRT_DIR}\msvcp140.dll"
    File "${CRT_DIR}\vcruntime140.dll"
    File "${CRT_DIR}\vcruntime140_1.dll"
  !endif
  SetOutPath "$TEMP" ; the plugin folder must not be the working directory when it is removed
  ClearErrors
  ExecWait '"$PLUGINSDIR\${APP_EXE}" --setup "$EXEPATH" "$INSTDIR" "${APP_GUID}"' $0
  ${If} ${FileExists} "$PLUGINSDIR\ui-opened"
    SetErrorLevel 0
    Quit
  ${EndIf}
FunctionEnd

Function .onInit
  SetShellVarContext current
  ReadEnvStr $progressFile "MINDPALACE_SETUP_PROGRESS"
  ReadEnvStr $noDesktop "MINDPALACE_SETUP_NO_DESKTOP"
  ReadEnvStr $0 "MINDPALACE_SETUP_LANG"
  ${If} $0 == "de"
    StrCpy $LANGUAGE ${LANG_GERMAN}
  ${ElseIf} $0 == "en"
    StrCpy $LANGUAGE ${LANG_ENGLISH}
  ${EndIf}
  ; one installer at a time (same mutex name as electron-builder's allowOnlyOneInstallerInstance); under the setup
  ; window the installer that opened it holds the mutex
  System::Call 'kernel32::CreateMutex(p 0, i 1, t "${APP_GUID}") p .r1 ?e'
  Pop $0
  ${If} $0 == 183
  ${AndIf} $progressFile == ""
    ${IfNot} ${Silent}
      MessageBox MB_OK|MB_ICONEXCLAMATION "$(AlreadyRunning)"
    ${EndIf}
    Abort
  ${EndIf}
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "--updated" $R1
  ${If} ${Errors}
    StrCpy $isUpdated "0"
  ${Else}
    StrCpy $isUpdated "1"
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "--force-run" $R1
  ${If} ${Errors}
    StrCpy $forceRun "0"
  ${Else}
    StrCpy $forceRun "1"
  ${EndIf}
  ${IfNot} ${Silent}
  ${AndIf} $isUpdated == "0"
    Call RunSetupWindow
  ${EndIf}
FunctionEnd

; Waits until $INSTDIR\Mindpalace.exe is not running any more (the updating app quits right after starting us).
Function WaitForApp
  StrCpy $R5 0
  ${DoWhile} ${FileExists} "$INSTDIR\${APP_EXE}"
    ClearErrors
    Rename "$INSTDIR\${APP_EXE}" "$INSTDIR\${APP_EXE}.check"
    ${IfNot} ${Errors}
      Rename "$INSTDIR\${APP_EXE}.check" "$INSTDIR\${APP_EXE}"
      ${Break}
    ${EndIf}
    IntOp $R5 $R5 + 1
    ${If} $R5 > 40
      ${If} ${Silent}
        SetErrorLevel 2
        Quit
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(StillRunning)" IDRETRY retry
      Quit
      retry:
      StrCpy $R5 0
    ${EndIf}
    Sleep 250
  ${Loop}
FunctionEnd

; An Electron install (0.1.x) in $INSTDIR: remove it with its own uninstaller, keeping app data and shortcuts.
Function RemoveElectronInstall
  ${IfNot} ${FileExists} "$INSTDIR\resources\app.asar"
    Return
  ${EndIf}
  DetailPrint "$(RemovingOld)"
  ${If} ${FileExists} "$INSTDIR\${UNINSTALLER}"
    InitPluginsDir
    CopyFiles /SILENT "$INSTDIR\${UNINSTALLER}" "$PLUGINSDIR\old-uninstaller.exe"
    StrCpy $R5 0
    ${Do}
      IntOp $R5 $R5 + 1
      ClearErrors
      ExecWait '"$PLUGINSDIR\old-uninstaller.exe" /S /KEEP_APP_DATA /currentuser --keep-shortcuts --updated _?=$INSTDIR' $R0
      ${If} ${Errors}
        ExecWait '"$INSTDIR\${UNINSTALLER}" /S /KEEP_APP_DATA /currentuser --keep-shortcuts --updated _?=$INSTDIR' $R0
      ${EndIf}
      ${If} $R0 == 0
      ${OrIf} $R5 >= 5
        ${Break}
      ${EndIf}
      Sleep 1000
    ${Loop}
  ${EndIf}
  ; whatever the old uninstaller left behind: only Electron's own files and folders
  SetOutPath "$TEMP"
  RMDir /r "$INSTDIR\resources"
  RMDir /r "$INSTDIR\locales"
  Delete "$INSTDIR\*.pak"
  Delete "$INSTDIR\*.bin"
  Delete "$INSTDIR\*.dat"
  Delete "$INSTDIR\*.dll"
  Delete "$INSTDIR\vk_swiftshader_icd.json"
  Delete "$INSTDIR\LICENSE.electron.txt"
  Delete "$INSTDIR\LICENSES.chromium.html"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${UNINSTALLER}"
FunctionEnd

!macro VcRuntimeInstalled _out
  SetRegView 64
  ClearErrors
  ReadRegDWORD ${_out} HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ${If} ${Errors}
    StrCpy ${_out} 0
  ${EndIf}
  SetRegView lastused
!macroend

Section "Install"
  SetShellVarContext current
  ${Step} "wait"
  Call WaitForApp
  ${Step} "old"
  Call RemoveElectronInstall

  ${Step} "files"
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\mindpalace-tools"
  File /r "${STAGE_DIR}\*.*"
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"

  ${Step} "links"
  ; shortcuts: the Start menu one always (Windows needs it with the AppUserModelID for notifications),
  ; the desktop one only on a fresh install (an update keeps the user's choice, like electron-builder)
  ; always rewritten: the Electron-era shortcut points at the same exe path, so Windows kept its old icon
  CreateShortCut "$SMPROGRAMS\${SHORTCUT_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  WinShell::SetLnkAUMI "$SMPROGRAMS\${SHORTCUT_NAME}.lnk" "${APP_ID}"
  ${If} $isUpdated == "0"
  ${AndIf} $noDesktop == ""
    CreateShortCut "$DESKTOP\${SHORTCUT_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
    WinShell::SetLnkAUMI "$DESKTOP\${SHORTCUT_NAME}.lnk" "${APP_ID}"
  ${EndIf}

  ; same exe path as the Electron install: flush the shell icon cache so taskbar, pins and shortcuts
  ; show the new icon instead of Electron's
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
  nsExec::Exec '"$SYSDIR\ie4uinit.exe" -show'

  WriteRegStr HKCU "Software\Classes\mindpalace" "" "URL:Mindpalace"
  WriteRegStr HKCU "Software\Classes\mindpalace" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\mindpalace\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
  WriteRegStr HKCU "${INSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${INSTALL_KEY}" "KeepShortcuts" "true"
  WriteRegStr HKCU "${INSTALL_KEY}" "ShortcutName" "${SHORTCUT_NAME}"
  WriteRegStr HKCU "${INSTALL_KEY}" "Language" "$LANGUAGE" ; for the uninstaller
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME} ${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser /S'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Comments" "$(About)"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"

  ; the built-in dictation (transcribe.cpp) and the MSVC build need the Visual C++ 2015-2022 runtime
  !insertmacro VcRuntimeInstalled $0
  ${If} $0 != 1
    ${Step} "runtime"
    InitPluginsDir
    DetailPrint "$(LoadingRuntime)"
    inetc::get /SILENT "https://aka.ms/vs/17/release/vc_redist.x64.exe" "$PLUGINSDIR\vc_redist.x64.exe" /END
    Pop $1
    ${If} $1 == "OK"
      ExecWait '"$PLUGINSDIR\vc_redist.x64.exe" /install /passive /norestart' $2
      DetailPrint "$(RuntimeResult) $2"
    ${EndIf}
  ${EndIf}

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  ${Step} "done"

  ; start the app: always after an interactive install, after a silent one only with --force-run
  ${IfNot} ${Silent}
  ${OrIf} $forceRun == "1"
    ${If} $isUpdated == "1"
      Exec '"$INSTDIR\${APP_EXE}" --updated'
    ${Else}
      Exec '"$INSTDIR\${APP_EXE}"'
    ${EndIf}
  ${EndIf}
SectionEnd

Function un.onInit
  SetShellVarContext current
  ReadRegStr $0 HKCU "${INSTALL_KEY}" "Language"
  ${If} $0 != ""
    StrCpy $LANGUAGE $0
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "--keep-shortcuts" $R1
  ${If} ${Errors}
    StrCpy $R9 "0"
  ${Else}
    StrCpy $R9 "1"
  ${EndIf}

  ; wait for a running app
  StrCpy $R5 0
  ${DoWhile} ${FileExists} "$INSTDIR\${APP_EXE}"
    ClearErrors
    Delete "$INSTDIR\${APP_EXE}"
    ${IfNot} ${Errors}
      ${Break}
    ${EndIf}
    IntOp $R5 $R5 + 1
    ${If} $R5 > 40
      ${IfNot} ${Silent}
        MessageBox MB_OK|MB_ICONEXCLAMATION "$(StillRunning)"
      ${EndIf}
      SetErrorLevel 2
      Quit
    ${EndIf}
    Sleep 250
  ${Loop}

  ; only our own files: never the data folder, never %APPDATA%\Mindpalace
  SetOutPath "$TEMP"
  Delete "$INSTDIR\*.dll"
  Delete "$INSTDIR\${UNINSTALLER}"
  RMDir /r "$INSTDIR\resources"
  RMDir /r "$INSTDIR\locales"
  RMDir /r "$INSTDIR\mindpalace-tools"
  RMDir "$INSTDIR"

  ${If} $R9 == "0"
    WinShell::UninstAppUserModelId "${APP_ID}"
    WinShell::UninstShortcut "$SMPROGRAMS\${SHORTCUT_NAME}.lnk"
    Delete "$SMPROGRAMS\${SHORTCUT_NAME}.lnk"
    WinShell::UninstShortcut "$DESKTOP\${SHORTCUT_NAME}.lnk"
    Delete "$DESKTOP\${SHORTCUT_NAME}.lnk"
  ${EndIf}

  DeleteRegKey HKCU "Software\Classes\mindpalace"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${INSTALL_KEY}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
