; Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
!macro NSIS_HOOK_PREINSTALL
  ${If} $UpdateMode = 1
  ${AndIf} ${FileExists} "$INSTDIR\fluffin.exe"
    StrCpy $R2 0
    ${Do}
      ClearErrors
      FileOpen $R3 "$INSTDIR\fluffin.exe" a
      ${IfNot} ${Errors}
        FileClose $R3
        ${ExitDo}
      ${EndIf}
      Sleep 250
      IntOp $R2 $R2 + 1
    ${LoopUntil} $R2 >= 40
    ClearErrors
  ${EndIf}
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Muse AI" "InstallLocation"
  ${If} $R0 != ""
    StrCpy $R1 $R0 1
    ${If} $R1 == '"'
      StrCpy $R0 $R0 -1 1
    ${EndIf}
    ${If} ${FileExists} "$R0\muse-ai.exe"
    ${AndIf} ${FileExists} "$R0\uninstall.exe"
      Push $R0
      !insertmacro CheckIfAppIsRunning "$R0\muse-ai.exe" "Muse AI"
      Pop $R0
      ExecWait '"$R0\uninstall.exe" /S _?=$R0' $R1
      ${If} $R1 = 0
      ${AndIfNot} ${FileExists} "$R0\muse-ai.exe"
        Delete "$R0\uninstall.exe"
        SetOutPath $TEMP
        RMDir "$R0"
        SetOutPath $INSTDIR
        DeleteRegKey HKCU "Software\Muse AI\Muse AI"
        DeleteRegKey /ifempty HKCU "Software\Muse AI"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
