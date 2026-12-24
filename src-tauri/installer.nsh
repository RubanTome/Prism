; Windows keeps the icons of installed programs in a cache, and would go on
; showing the one of the previous version in the taskbar and the Start menu.
!macro NSIS_HOOK_POSTINSTALL
  ; SHCNE_ASSOCCHANGED, SHCNF_IDLIST
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
