!macro NSIS_HOOK_POSTINSTALL
  IfSilent voxen_done
  StrCmp $PassiveMode "1" voxen_done
  MessageBox MB_YESNO "Enable local Chinese translation? Setup will download Intel OpenMP from PyPI and show its license. Choose No for transcription only." /SD IDNO IDNO voxen_done
  DetailPrint "Downloading and verifying Intel OpenMP..."
  Push $0
  ClearErrors
  ExecWait '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -STA -WindowStyle Hidden -ExecutionPolicy RemoteSigned -File "$INSTDIR\translation\Install-OpenMP.ps1"' $0
  IfErrors voxen_failed
  StrCmp $0 0 voxen_finished
  StrCmp $0 2 voxen_finished
  voxen_failed:
    MessageBox MB_OK "Intel OpenMP was not installed. To enable translation, rerun setup with Internet access." /SD IDOK
  voxen_finished:
  Pop $0
  voxen_done:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\translation\libiomp5md.dll"
  Delete "$INSTDIR\translation\IntelOpenMP-License.txt"
!macroend
