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
  !if "${ARCH}" == "arm64"
    ${IfNot} ${IsNativeARM64}
    ${OrIfNot} ${AtLeastWin11}
      !insertmacro Stop "$(BV_NeedARM64)"
    ${EndIf}
  !else
    ${IfNot} ${IsNativeAMD64}
      !insertmacro Stop "$(BV_NeedX64)"
    ${EndIf}
    ${IfNot} ${AtLeastWin10}
      !insertmacro Stop "$(BV_NeedWindows)"
    ${EndIf}
  !endif
  !insertmacro UseScope all
  ReadRegStr $MachinePath SHCTX "${ARP}" "InstallLocation"
  !insertmacro UseScope current
  ReadRegStr $UserPath SHCTX "${ARP}" "InstallLocation"
  ; For an interactive upgrade, prefer the only installed copy. Fresh,
  ; silent and explicit-destination installs retain their usual defaults.
  ${IfNot} ${Silent}
  ${AndIf} $INSTDIR == ""
  ${AndIf} $UserPath == ""
  ${AndIf} $MachinePath != ""
  ${AndIf} ${FileExists} "$MachinePath\Uninstall.exe"
    !insertmacro UseScope all
    StrCpy $INSTDIR "$MachinePath"
  ${EndIf}
  ${If} $MachinePath == ""
    !ifdef TEST_CASE
      StrCpy $MachinePath "$EXEDIR\公共安装 目录\BlinkView"
    !else
      StrCpy $MachinePath "$PROGRAMFILES64\BlinkView"
    !endif
  ${EndIf}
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

; Windows may launch the uninstaller using the 8.3 spelling of its folder.
; Keep the registered spelling for command and shortcut comparisons. Never
; treat missing/unreadable paths or different folders as a match.
!macro ReadLocation
  ReadRegStr $0 SHCTX "${ARP}" "InstallLocation"
  ${If} $0 != ""
  ${AndIf} $0 != "$INSTDIR"
    StrCpy $4 "$INSTDIR"
    System::Call 'kernel32::GetLongPathNameW(w r4, w .r5, i ${NSIS_MAX_STRLEN}) i .r6'
    System::Call 'kernel32::GetLongPathNameW(w r0, w .r7, i ${NSIS_MAX_STRLEN}) i .r8'
    ${If} $6 > 0
    ${AndIf} $6 < ${NSIS_MAX_STRLEN}
    ${AndIf} $8 == $6
    ${AndIf} $5 == $7
      StrCpy $INSTDIR "$0"
    ${EndIf}
  ${EndIf}
!macroend

Function CheckLocation
  ; The longest license path must still fit in an ordinary Win32 path.
  StrLen $0 "$INSTDIR"
  ${If} $0 > 175
    !insertmacro Stop "$(BV_LongPath)"
  ${EndIf}
  StrCpy $1 "$INSTDIR" 2 1
  ${If} $0 < 4
  ${OrIf} $1 != ":\"
    !insertmacro Stop "$(BV_BadPath)"
  ${EndIf}
  StrCpy $1 "$INSTDIR" 3
  System::Call 'kernel32::GetDriveTypeW(w r1) i .r0'
  ${If} $0 != 3
  ${AndIf} $0 != 2
    !insertmacro Stop "$(BV_BadDrive)"
  ${EndIf}
  ; NSIS GetFullPathName fails on new folders. The Win32 API normalizes
  ; the name without touching the disk, even before admin approval.
  StrCpy $3 "$INSTDIR"
  System::Call 'kernel32::GetFullPathNameW(w r3, i ${NSIS_MAX_STRLEN}, w .r0, p 0) i .r1'
  ${If} $1 == 0
  ${OrIf} $1 >= ${NSIS_MAX_STRLEN}
  ${OrIf} $0 != $3
    !insertmacro Stop "$(BV_BadPath)"
  ${EndIf}
  ${If} $0 == "$WINDIR"
  ${OrIf} $0 == "$SYSDIR"
  ${OrIf} $0 == "$PROGRAMFILES64"
  ${OrIf} $0 == "$PROGRAMFILES32"
  ${OrIf} $0 == "$PROFILE"
  ${OrIf} $0 == "$LOCALAPPDATA"
    !insertmacro Stop "$(BV_Protected)"
  ${EndIf}
  !insertmacro ReadLocation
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
  System::Call 'kernel32::GetFileAttributesW(w r3) i .r0 ?e'
  Pop $1
  ${If} $0 == -1
    ${If} $1 == 2 ; ERROR_FILE_NOT_FOUND
    ${OrIf} $1 == 3 ; ERROR_PATH_NOT_FOUND
      ClearErrors
      Return
    ${EndIf}
    !insertmacro Stop "$(BV_Inaccessible)"
  ${EndIf}
  IntOp $0 $0 & 0x410 ; FILE_ATTRIBUTE_DIRECTORY, without a reparse point
  ${If} $0 != 16
    !insertmacro Stop "$(BV_Conflict)"
  ${EndIf}
  ClearErrors
  FindFirst $0 $1 "$INSTDIR\*"
  ${If} ${Errors}
    !insertmacro Stop "$(BV_Inaccessible)"
  ${EndIf}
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
  !insertmacro ReadLocation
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
    !insertmacro ReadLocation
    ${If} $0 != "$INSTDIR"
      !insertmacro Stop "$(BV_WrongPath)"
    ${EndIf}
  ${EndIf}
  ClearErrors
FunctionEnd
