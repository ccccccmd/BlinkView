; Offline Windows setup. Build with scripts/installer.py.
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS all
SetCompressor /SOLID zlib
SetDateSave off
CRCCheck force
AllowSkipFiles off
Name "BlinkView"
Caption "$(BV_InstallTitle)"
UninstallCaption "$(BV_RemoveTitle)"
OutFile "BlinkView-v${VERSION}-win-${ARCH}-Setup.exe"
BrandingText "BlinkView   ·   ${VERSION}   /   ${ARCH}"
SetFont /LANG=2052 "Microsoft YaHei UI" 9
SetFont /LANG=1033 "Segoe UI" 9
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "BlinkView"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=2052 "FileDescription" "BlinkView 安装程序"
VIAddVersionKey /LANG=2052 "LegalCopyright" "BlinkView contributors"
VIAddVersionKey /LANG=1033 "ProductName" "BlinkView"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=1033 "FileDescription" "BlinkView setup"
VIAddVersionKey /LANG=1033 "LegalCopyright" "BlinkView contributors"

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include x64.nsh
!include WinVer.nsh
!include nsDialogs.nsh
!define MUI_ICON "BlinkView.ico"
!define MUI_UNICON "BlinkView.ico"
!define MUI_HEADER_TRANSPARENT_TEXT
!define MUI_INSTFILESPAGE_PROGRESSBAR smooth

; Tests substitute only the locations. No runtime switch can redirect setup.
Var Scope
Var Elevated
Var UserPath
Var MachinePath
Var CreateDesktop
!ifdef TEST_CASE
  !define REG "Software\BlinkView-Test-${TEST_CASE}\$Scope"
  !define START "$INSTDIR\..\Menu\BlinkView.lnk"
  !define DESK "$INSTDIR\..\Desktop\BlinkView.lnk"
!else
  !define REG "Software"
  !define START "$SMPROGRAMS\BlinkView.lnk"
  !define DESK "$DESKTOP\BlinkView.lnk"
!endif
!include shell.nsh
!include payload.nsh

Page custom SetupPage SaveOptions
!insertmacro MUI_PAGE_INSTFILES
Page custom SuccessPage LaunchSelection
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(BV_UninstallInfo)"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
!include strings.nsh

!macro Stop message
  MessageBox MB_OK|MB_ICONEXCLAMATION "${message}" /SD IDOK
  SetErrorLevel 2
  Abort
!macroend

!macro SetLocale
  System::Call "kernel32::GetUserDefaultUILanguage() i .r0"
  IntOp $0 $0 & 0x03FF
  StrCpy $LANGUAGE 1033
  ${If} $0 == 4
    StrCpy $LANGUAGE 2052
  ${EndIf}
  ${GetParameters} $0
  ${GetOptions} $0 "/LANG=" $1
  ${If} $1 == "en"
    StrCpy $LANGUAGE 1033
  ${ElseIf} $1 == "zh-CN"
    StrCpy $LANGUAGE 2052
  ${EndIf}
  ClearErrors
!macroend

!include scope.nsh
!include wizard.nsh

!macro CheckViewerClosed
  ${If} ${FileExists} "$INSTDIR\BlinkView.exe"
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\BlinkView.exe", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p .r0'
    ${If} $0 == -1
      !insertmacro Stop "$(BV_ViewerOpen)"
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
!macroend

!macro AddLink path flag
  ${IfNot} ${FileExists} "${path}"
    ClearErrors
    CreateShortcut "${path}" "$INSTDIR\BlinkView.exe" "" "$INSTDIR\BlinkView.exe" 0
    ${IfNot} ${Errors}
      WriteRegDWORD SHCTX "${ARP}" "${flag}" 1
    ${EndIf}
  ${EndIf}
!macroend

!macro RemoveLink path flag
  ReadRegDWORD $0 SHCTX "${ARP}" "${flag}"
  ${If} $0 == 1
    Delete "${path}"
    DeleteRegValue SHCTX "${ARP}" "${flag}"
  ${EndIf}
!macroend

Section "BlinkView"
  Call RequireAdministrator
  !insertmacro LockSetup
  Call CheckLocation
  !ifdef TEST_CASE
    CreateDirectory "$INSTDIR\..\Menu"
    CreateDirectory "$INSTDIR\..\Desktop"
  !endif
  !insertmacro CheckViewerClosed
  ClearErrors
  !insertmacro InstallPayload
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  ${If} ${Errors}
    !insertmacro Stop "$(BV_WriteFail)"
  ${EndIf}
  Call RegisterUninstall
  Call RegisterShell
  ${If} ${Errors}
    !insertmacro Stop "$(BV_RegFail)"
  ${EndIf}
  !insertmacro AddLink "${START}" "StartLink"
  ${If} $CreateDesktop == 1
    !insertmacro AddLink "${DESK}" "DesktopLink"
  ${Else}
    !insertmacro RemoveLink "${DESK}" "DesktopLink"
  ${EndIf}
  ; Advance directly to the custom finish page after a successful install.
  SetErrorLevel 0
  SetAutoClose true
SectionEnd

Section "Uninstall"
  !insertmacro LockSetup
  !insertmacro CheckViewerClosed
  ClearErrors
  Delete "$INSTDIR\BlinkView.exe"
  ${If} ${FileExists} "$INSTDIR\BlinkView.exe"
    !insertmacro Stop "$(BV_RemoveFail)"
  ${EndIf}
  !insertmacro RemoveLink "${START}" "StartLink"
  !insertmacro RemoveLink "${DESK}" "DesktopLink"
  Call un.UnregisterShell
  !insertmacro RemoveDocuments
  Delete "$INSTDIR\Uninstall.exe"
  DeleteRegKey SHCTX "${ARP}"
  RMDir "$INSTDIR"
SectionEnd
