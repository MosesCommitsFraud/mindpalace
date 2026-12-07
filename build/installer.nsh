; Included by electron-builder's NSIS installer (build/installer.nsh is picked up automatically).
;
; The built-in dictation engine (transcribe.cpp / ggml DLLs) needs the Microsoft Visual C++ 2015-2022
; runtime (x64). Electron does not ship it, so the installer downloads and installs it when it is
; missing. A failed download does not fail the installation: Settings > Diktieren offers the same
; install later (electron/vcRuntime.ts).

!macro mindpalaceVcRuntimeInstalled _out
  SetRegView 64
  ClearErrors
  ReadRegDWORD ${_out} HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ${If} ${Errors}
    StrCpy ${_out} 0
  ${EndIf}
  SetRegView lastused
!macroend

!macro customInstall
  !insertmacro mindpalaceVcRuntimeInstalled $0
  ${If} $0 != 1
    InitPluginsDir
    DetailPrint "Lade Microsoft Visual C++ Runtime (für das Diktieren) ..."
    inetc::get /SILENT "https://aka.ms/vs/17/release/vc_redist.x64.exe" "$PLUGINSDIR\vc_redist.x64.exe" /END
    Pop $1
    ${If} $1 == "OK"
      DetailPrint "Installiere Microsoft Visual C++ Runtime ..."
      ; Windows asks for administrator rights; /passive shows only a small progress bar.
      ExecWait '"$PLUGINSDIR\vc_redist.x64.exe" /install /passive /norestart' $2
      DetailPrint "Visual C++ Runtime: Ergebnis $2"
    ${Else}
      DetailPrint "Visual C++ Runtime konnte nicht geladen werden ($1). Mindpalace bietet die Installation später unter Einstellungen > Diktieren an."
    ${EndIf}
  ${EndIf}
!macroend
