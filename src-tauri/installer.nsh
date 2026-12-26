; Prism used to be installed for one user, in a folder any program can change.
; That copy is removed, its settings stay.
!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $0 HKCU "${UNINSTKEY}" "UninstallString"
  ReadRegStr $1 HKCU "${UNINSTKEY}" "InstallLocation"
  ${If} $0 != ""
  ${AndIf} $1 != ""
    ; Without its quotes
    StrCpy $1 $1 -1 1
    ; _?= makes the uninstaller run in place, so that it can be waited for.
    ExecWait '$0 /S _?=$1'
    Delete "$1\uninstall.exe"
    RMDir "$1"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Windows keeps the icons of installed programs in a cache, and would go on
  ; showing the one of the previous version in the taskbar and the Start menu.
  ; SHCNE_ASSOCCHANGED, SHCNF_IDLIST
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  ; The codes are in memory.rs: 10 when the driver is missing, 11 when it is not.
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --memory-status' $0
  ${If} $0 = 10
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
    ${OrIf} $UpdateMode = 1
      ; Nobody can agree. The Hardware page of Prism offers the same.
      StrCpy $0 0
    ${Else}
      ${If} $LANGUAGE = 1036
        StrCpy $1 "Prism peut aussi piloter l'éclairage de votre mémoire Corsair.$\n$\nPour cela, il installe PawnIO, un pilote signé qui donne aux programmes administrateurs un accès complet au PC. Des blocages par l'anti-cheat FACEIT ont été signalés.$\n$\nActiver l'éclairage de la mémoire ?"
      ${Else}
        StrCpy $1 "Prism can also control the lights of your Corsair memory.$\n$\nTo do so, it installs PawnIO, a signed driver that gives administrator programs full access to the PC. The FACEIT anti-cheat has been reported to block it.$\n$\nEnable the memory lights?"
      ${EndIf}
      MessageBox MB_YESNO|MB_ICONQUESTION "$1" IDYES +2
      StrCpy $0 0
    ${EndIf}
  ${EndIf}
  ${If} $0 >= 10
    DetailPrint "PawnIO"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --setup-memory'
  ${EndIf}
!macroend

; PawnIO stays: other programs may use it, and it has its own uninstaller.
!macro NSIS_HOOK_PREUNINSTALL
  ; Left by an update, see update.rs
  Delete "$INSTDIR\update.exe"
  ${If} $UpdateMode <> 1
    nsExec::Exec '"$SYSDIR\schtasks.exe" /delete /f /tn Prism'
    Pop $0
    nsExec::Exec '"$SYSDIR\schtasks.exe" /delete /f /tn PrismBackground'
    Pop $0
    ; Starting with Windows, see startup.rs
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Prism"
  ${EndIf}
!macroend
