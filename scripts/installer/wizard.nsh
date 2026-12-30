Var DesktopBox
Var StartBox
Var SettingsBox
Var PageDialog
Var UserOption
Var AllOption
Var Location
Var Browse

Function SetInstallButton
  GetDlgItem $0 $HWNDPARENT 1
  ${NSD_SetText} $0 "$(BV_InstallNow)"
  ${If} $Scope == "all"
  ${AndIf} $Elevated == 0
    SendMessage $0 0x160C 0 1 ; BCM_SETSHIELD
  ${Else}
    SendMessage $0 0x160C 0 0
  ${EndIf}
FunctionEnd

Function ChooseScope
  Pop $0
  ${NSD_GetState} $AllOption $1
  ${If} $1 == ${BST_CHECKED}
  ${AndIf} $Scope == "current"
    ${NSD_GetText} $Location $UserPath
    !insertmacro UseScope all
    StrCpy $INSTDIR "$MachinePath"
  ${ElseIf} $1 != ${BST_CHECKED}
  ${AndIf} $Scope == "all"
    ${NSD_GetText} $Location $MachinePath
    !insertmacro UseScope current
    StrCpy $INSTDIR "$UserPath"
  ${Else}
    Return
  ${EndIf}
  ${NSD_SetText} $Location "$INSTDIR"
  Call SetInstallButton
FunctionEnd

Function ChooseFolder
  Pop $0
  ${NSD_GetText} $Location $1
  nsDialogs::SelectFolderDialog "$(BV_Location)" "$1"
  Pop $1
  ${If} $1 != error
  ${AndIf} $1 != ""
    ${GetFileName} "$1" $2
    ${If} $2 != "BlinkView"
      ${GetRoot} "$1" $2
      ${If} $1 == "$2\"
        StrCpy $1 "$2"
      ${EndIf}
      StrCpy $1 "$1\BlinkView"
    ${EndIf}
    ${NSD_SetText} $Location "$1"
  ${EndIf}
FunctionEnd

Function ShowDisclaimer
  Pop $0
  MessageBox MB_OK|MB_ICONINFORMATION "$(BV_Disclaimer)"
FunctionEnd

Function SetupPage
  !insertmacro MUI_HEADER_TEXT "$(BV_InstallTitle)" "$(BV_Intro)"
  nsDialogs::Create 1018
  Pop $PageDialog
  ${If} $PageDialog == error
    Abort
  ${EndIf}
  ${NSD_CreateFirstRadioButton} 0 2u 100% 14u "$(BV_Scope)"
  Pop $UserOption
  ${NSD_CreateAdditionalRadioButton} 0 20u 100% 14u "$(BV_Everyone)"
  Pop $AllOption
  ${If} $Scope == "all"
    ${NSD_Check} $AllOption
    !ifndef TEST_CASE
      ${If} $Elevated == 1
        EnableWindow $UserOption 0
      ${EndIf}
    !endif
  ${Else}
    ${NSD_Check} $UserOption
  ${EndIf}
  ${NSD_OnClick} $UserOption ChooseScope
  ${NSD_OnClick} $AllOption ChooseScope
  ${NSD_CreateLabel} 0 43u 100% 13u "$(BV_Location)"
  Pop $0
  ${NSD_CreateText} 0 57u -58u 16u "$INSTDIR"
  Pop $Location
  ${NSD_CreateBrowseButton} -54u 56u 54u 18u "$(BV_Browse)"
  Pop $Browse
  ${NSD_OnClick} $Browse ChooseFolder
  ${NSD_CreateCheckBox} 0 84u 100% 14u "$(BV_Desktop)"
  Pop $DesktopBox
  ${NSD_SetState} $DesktopBox $CreateDesktop
  ${NSD_CreateLabel} 0 102u 100% 24u "$(BV_Defaults)"
  Pop $0
  ${NSD_CreateLink} 0 128u 100% 13u "$(BV_DisclaimerLink)"
  Pop $0
  ${NSD_OnClick} $0 ShowDisclaimer
  Call SetInstallButton
  nsDialogs::Show
FunctionEnd

Function SaveOptions
  ${NSD_GetState} $DesktopBox $CreateDesktop
  ; Reject invalid characters instead of silently accepting a different name.
  ${NSD_GetText} $Location $0
  StrCpy $1 "$0" 1 -1
  ${If} $1 == "\"
    StrCpy $0 "$0" -1
  ${EndIf}
  StrCpy $INSTDIR "$0"
  ${If} $0 != "$INSTDIR"
    !insertmacro Stop "$(BV_BadPath)"
  ${EndIf}
  Call CheckLocation
  Call RequireAdministrator
FunctionEnd

Function SuccessPage
  !insertmacro MUI_HEADER_TEXT "$(BV_Finished)" "$(BV_Ready)"
  nsDialogs::Create 1018
  Pop $PageDialog
  ${If} $PageDialog == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 5u 100% 30u "$(BV_QuickStart)"
  Pop $0
  ; Do not start a viewer or open another account's settings as administrator.
  ${If} $Elevated == 0
  ${AndIf} $Scope == "current"
    ${NSD_CreateCheckBox} 0 46u 100% 14u "$(BV_Launch)"
    Pop $StartBox
    ${NSD_Check} $StartBox
    ${NSD_CreateCheckBox} 0 67u 100% 14u "$(BV_Settings)"
    Pop $SettingsBox
  ${Else}
    ${NSD_CreateLabel} 0 46u 100% 30u "$(BV_LaunchFrom)"
    Pop $0
  ${EndIf}
  ${NSD_CreateLabel} 0 95u 100% 28u "$(BV_ChooseTypes)"
  Pop $0
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 0x160C 0 0 ; No elevation is needed to finish.
  ${NSD_SetText} $0 "$(BV_FinishNow)"
  nsDialogs::Show
FunctionEnd

Function LaunchSelection
  ${If} $Scope == "current"
  ${AndIf} $Elevated == 0
    ${NSD_GetState} $StartBox $0
    ${If} $0 == ${BST_CHECKED}
      SetOutPath "$INSTDIR"
      Exec '"$INSTDIR\BlinkView.exe"'
    ${EndIf}
    ${NSD_GetState} $SettingsBox $0
    ${If} $0 == ${BST_CHECKED}
      !ifndef TEST_CASE
        ExecShell "open" "ms-settings:defaultapps?registeredAppUser=BlinkView"
      !endif
    ${EndIf}
  ${EndIf}
FunctionEnd
