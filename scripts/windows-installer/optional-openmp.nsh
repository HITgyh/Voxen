; Guard custom /D paths as well as interactive installs.
!macro VoxenCheckOther binary
  !if "${MAINBINARYNAME}" != "${binary}"
    IfFileExists "$INSTDIR\${binary}.exe" 0 +3
    MessageBox MB_ICONSTOP|MB_OK "Another Voxen edition is installed here. Choose a separate directory." /SD IDOK
    Abort
  !endif
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro VoxenCheckOther "voxen"
  !insertmacro VoxenCheckOther "voxen-lite"
  !insertmacro VoxenCheckOther "voxen-beta"
  !insertmacro VoxenCheckOther "voxen-lite-beta"
!macroend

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
  ${If} $UpdateMode <> 1
    Push $0
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    ${If} $0 == '"$INSTDIR\${MAINBINARYNAME}.exe"'
      DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    ${EndIf}
    Pop $0
  ${EndIf}
  Delete "$INSTDIR\translation\libiomp5md.dll"
  Delete "$INSTDIR\translation\IntelOpenMP-License.txt"
!macroend
