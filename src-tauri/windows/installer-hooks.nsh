; Remove the pre-v1.0 executable after an in-place upgrade or uninstall.
!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\rightclick-ai.exe"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\rightclick-ai.exe"
!macroend
