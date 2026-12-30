; Use the chosen shell context for every entry. Never set an extension default or change UserChoice.
!define CLASSES "${REG}\Classes"
!define PROGID "BlinkView.Image"
!define CLASS "${CLASSES}\${PROGID}"
!define CAP "${REG}\BlinkView\Capabilities"
!define REGISTERED "${REG}\RegisteredApplications"
!define ARP "${REG}\Microsoft\Windows\CurrentVersion\Uninstall\BlinkView"

!macro EachFormat operation
  !insertmacro ${operation} jpg
  !insertmacro ${operation} jpeg
  !insertmacro ${operation} jpe
  !insertmacro ${operation} jfif
  !insertmacro ${operation} png
  !insertmacro ${operation} webp
  !insertmacro ${operation} bmp
  !insertmacro ${operation} dib
  !insertmacro ${operation} gif
  !insertmacro ${operation} tif
  !insertmacro ${operation} tiff
  !insertmacro ${operation} ico
  !insertmacro ${operation} heic
  !insertmacro ${operation} heif
  !insertmacro ${operation} avif
  !insertmacro ${operation} jxr
!macroend

!macro AddType ext
  WriteRegStr SHCTX "${CLASSES}\.${ext}\OpenWithProgids" "${PROGID}" ""
  WriteRegStr SHCTX "${CAP}\FileAssociations" ".${ext}" "${PROGID}"
!macroend

!macro RemoveType ext
  DeleteRegValue SHCTX "${CLASSES}\.${ext}\OpenWithProgids" "${PROGID}"
  DeleteRegKey /ifempty SHCTX "${CLASSES}\.${ext}\OpenWithProgids"
  DeleteRegKey /ifempty SHCTX "${CLASSES}\.${ext}"
  DeleteRegValue SHCTX "${CAP}\FileAssociations" ".${ext}"
!macroend

!macro AnnounceAssociations
  !ifndef TEST_CASE
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  !endif
!macroend

Function RegisterShell
  WriteRegStr SHCTX "${CLASS}" "" "$(BV_ImageType)"
  WriteRegStr SHCTX "${CLASS}\DefaultIcon" "" '"$INSTDIR\BlinkView.exe",0'
  WriteRegStr SHCTX "${CLASS}\shell\open\command" "" '"$INSTDIR\BlinkView.exe" "%1"'
  WriteRegStr SHCTX "${CLASS}\Application" "ApplicationName" "BlinkView"
  WriteRegStr SHCTX "${CLASS}\Application" "ApplicationIcon" '"$INSTDIR\BlinkView.exe",0'
  WriteRegStr SHCTX "${CAP}" "ApplicationName" "BlinkView"
  WriteRegStr SHCTX "${CAP}" "ApplicationDescription" "$(BV_ShellDesc)"
  WriteRegStr SHCTX "${CAP}" "ApplicationIcon" '"$INSTDIR\BlinkView.exe",0'
  !insertmacro EachFormat AddType
  WriteRegStr SHCTX "${REGISTERED}" "BlinkView" "${CAP}"
  !insertmacro AnnounceAssociations
FunctionEnd

Function un.UnregisterShell
  ReadRegStr $0 SHCTX "${REGISTERED}" "BlinkView"
  ${If} $0 == "${CAP}"
    DeleteRegValue SHCTX "${REGISTERED}" "BlinkView"
  ${EndIf}
  !insertmacro EachFormat RemoveType
  DeleteRegKey /ifempty SHCTX "${CAP}\FileAssociations"
  DeleteRegValue SHCTX "${CAP}" "ApplicationName"
  DeleteRegValue SHCTX "${CAP}" "ApplicationDescription"
  DeleteRegValue SHCTX "${CAP}" "ApplicationIcon"
  DeleteRegKey /ifempty SHCTX "${CAP}"
  DeleteRegKey /ifempty SHCTX "${REG}\BlinkView"
  ReadRegStr $0 SHCTX "${CLASS}\shell\open\command" ""
  ${If} $0 == '"$INSTDIR\BlinkView.exe" "%1"'
    DeleteRegKey SHCTX "${CLASS}"
  ${EndIf}
  !insertmacro AnnounceAssociations
FunctionEnd

Function RegisterUninstall
  WriteRegStr SHCTX "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr SHCTX "${ARP}" "DisplayName" "BlinkView"
  WriteRegStr SHCTX "${ARP}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${ARP}" "DisplayIcon" '"$INSTDIR\BlinkView.exe",0'
  WriteRegStr SHCTX "${ARP}" "Publisher" "BlinkView"
  WriteRegStr SHCTX "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr SHCTX "${ARP}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD SHCTX "${ARP}" "NoModify" 1
  WriteRegDWORD SHCTX "${ARP}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD SHCTX "${ARP}" "EstimatedSize" $0
FunctionEnd
