; The test build maps both scopes into distinct branches of one disposable HKCU key.
!macro UseScope which
  StrCpy $Scope "${which}"
  !ifdef TEST_CASE
    SetShellVarContext current
  !else
    SetShellVarContext ${which}
  !endif
!macroend

!macro Prepare
  SetRegView 64
  !insertmacro SetLocale
  !ifdef TEST_CASE
    StrCpy $Elevated 0
  !else
    UserInfo::GetAccountType
    Pop $0
    StrCpy $Elevated 0
    ${If} $0 == "Admin"
      StrCpy $Elevated 1
    ${EndIf}
  !endif
!macroend

!macro LockSetup
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\BlinkViewSetup-8F725D7B-$Scope") p .r0 ?e'
  Pop $1
  ${If} $0 == 0
  ${OrIf} $1 == 183
    !insertmacro Stop "$(BV_Busy)"
  ${EndIf}
!macroend

Function .onInit
  !insertmacro Prepare
  ${IfNot} ${IsNativeAMD64}
    !insertmacro Stop "$(BV_NeedX64)"
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    !insertmacro Stop "$(BV_NeedWindows)"
  ${EndIf}
  !insertmacro UseScope all
  ReadRegStr $MachinePath SHCTX "${ARP}" "InstallLocation"
  ${If} $MachinePath == ""
    !ifdef TEST_CASE
      StrCpy $MachinePath "$EXEDIR\公共安装 目录\BlinkView"
    !else
      StrCpy $MachinePath "$PROGRAMFILES64\BlinkView"
    !endif
  ${EndIf}
  !insertmacro UseScope current
  ReadRegStr $UserPath SHCTX "${ARP}" "InstallLocation"
  ${If} $UserPath == ""
    !ifdef TEST_CASE
      StrCpy $UserPath "$EXEDIR\安装测试 目录\BlinkView"
    !else
      StrCpy $UserPath "$LOCALAPPDATA\Programs\BlinkView"
    !endif
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/ALLUSERS" $1
  ${IfNot} ${Errors}
    !insertmacro UseScope all
    ${If} $INSTDIR == ""
      StrCpy $INSTDIR "$MachinePath"
    ${EndIf}
  ${ElseIf} $INSTDIR == ""
    StrCpy $INSTDIR "$UserPath"
  ${EndIf}
  StrCpy $CreateDesktop 0
  ReadRegDWORD $1 SHCTX "${ARP}" "DesktopLink"
  ${If} $1 == 1
  ${AndIf} ${FileExists} "${DESK}"
    StrCpy $CreateDesktop 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/DESKTOP" $1
  ${IfNot} ${Errors}
    StrCpy $CreateDesktop 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/NODESKTOP" $1
  ${IfNot} ${Errors}
    StrCpy $CreateDesktop 0
  ${EndIf}
  ClearErrors
FunctionEnd

Function CheckLocation
  ; The longest license path must still fit in an ordinary Win32 path.
  StrLen $0 "$INSTDIR"
  StrCpy $1 "$INSTDIR" 2 1
  ${If} $0 < 4
  ${OrIf} $0 > 175
  ${OrIf} $1 != ":\"
    !insertmacro Stop "$(BV_BadPath)"
  ${EndIf}
  StrCpy $1 "$INSTDIR" 3
  System::Call 'kernel32::GetDriveTypeW(w r1) i .r0'
  ${If} $0 != 3
  ${AndIf} $0 != 2
    !insertmacro Stop "$(BV_BadPath)"
  ${EndIf}
  ClearErrors
  GetFullPathName $0 "$INSTDIR"
  ${If} ${Errors}
  ${OrIf} $0 != "$INSTDIR"
  ${OrIf} $0 == "$WINDIR"
  ${OrIf} $0 == "$SYSDIR"
  ${OrIf} $0 == "$PROGRAMFILES64"
  ${OrIf} $0 == "$PROGRAMFILES32"
  ${OrIf} $0 == "$PROFILE"
  ${OrIf} $0 == "$LOCALAPPDATA"
    !insertmacro Stop "$(BV_BadPath)"
  ${EndIf}
  ReadRegStr $0 SHCTX "${ARP}" "InstallLocation"
  ${If} $0 != ""
    ${If} $0 != "$INSTDIR"
      !insertmacro Stop "$(BV_Move)"
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\Uninstall.exe"
      ClearErrors
      Return
    ${EndIf}
  ${EndIf}
  ; A new install accepts a missing directory or an empty one.
  ClearErrors
  FindFirst $0 $1 "$INSTDIR\*"
  ${DoWhile} $1 != ""
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      FindClose $0
      !insertmacro Stop "$(BV_Conflict)"
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  ClearErrors
FunctionEnd

Function RequireAdministrator
  !ifndef TEST_CASE
    ${If} $Scope == "all"
    ${AndIf} $Elevated == 0
      ${If} ${Silent}
        !insertmacro Stop "$(BV_Admin)"
      ${EndIf}
      StrCpy $1 "en"
      ${If} $LANGUAGE == 2052
        StrCpy $1 "zh-CN"
      ${EndIf}
      StrCpy $2 "/NODESKTOP"
      ${If} $CreateDesktop == 1
        StrCpy $2 "/DESKTOP"
      ${EndIf}
      ; The elevated copy presents the destination for confirmation again.
      ClearErrors
      ExecShell "runas" "$EXEPATH" '/ALLUSERS $2 /LANG=$1 /D=$INSTDIR'
      ${If} ${Errors}
        !insertmacro Stop "$(BV_Admin)"
      ${EndIf}
      Quit
    ${EndIf}
  !endif
FunctionEnd

Function un.onInit
  !insertmacro Prepare
  !insertmacro UseScope all
  ReadRegStr $0 SHCTX "${ARP}" "InstallLocation"
  ${If} $0 == "$INSTDIR"
    !ifndef TEST_CASE
      ${If} $Elevated == 0
        ${If} ${Silent}
          !insertmacro Stop "$(BV_Admin)"
        ${EndIf}
        ClearErrors
        ExecShell "runas" "$INSTDIR\Uninstall.exe"
        ${If} ${Errors}
          !insertmacro Stop "$(BV_Admin)"
        ${EndIf}
        Quit
      ${EndIf}
    !endif
  ${Else}
    !insertmacro UseScope current
    ReadRegStr $0 SHCTX "${ARP}" "InstallLocation"
    ${If} $0 != "$INSTDIR"
      !insertmacro Stop "$(BV_WrongPath)"
    ${EndIf}
  ${EndIf}
  ClearErrors
FunctionEnd
