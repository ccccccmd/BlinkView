; Use the chosen shell context for every entry. Never set an extension default or change UserChoice.
!define CLASSES "${REG}\Classes"
!define PROGID "BlinkView.Image"
!define CLASS "${CLASSES}\${PROGID}"
!define APPLICATION "${CLASSES}\Applications\BlinkView.exe"
!define ASSOCIATIONS "${CLASSES}\SystemFileAssociations"
!define OPEN_IMAGE '"$INSTDIR\BlinkView.exe" "%1"'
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
  WriteRegStr SHCTX "${APPLICATION}\SupportedTypes" ".${ext}" ""
  ; An image-specific static verb is independent of the default handler.
  !define VERB "${ASSOCIATIONS}\.${ext}\shell\BlinkView.Open"
  WriteRegStr SHCTX "${VERB}" "" "$(BV_ContextOpen)"
  WriteRegStr SHCTX "${VERB}" "Icon" '"$INSTDIR\BlinkView.exe",0'
  WriteRegStr SHCTX "${VERB}" "MultiSelectModel" "Single"
  WriteRegStr SHCTX "${VERB}\command" "" '${OPEN_IMAGE}'
  !undef VERB
!macroend

!macro RemoveType ext
  !define VERB "${ASSOCIATIONS}\.${ext}\shell\BlinkView.Open"
  ReadRegStr $0 SHCTX "${VERB}\command" ""
  ${If} $0 == '${OPEN_IMAGE}'
    DeleteRegKey SHCTX "${VERB}"
    DeleteRegKey /ifempty SHCTX "${ASSOCIATIONS}\.${ext}\shell"
    DeleteRegKey /ifempty SHCTX "${ASSOCIATIONS}\.${ext}"
  ${EndIf}
  !undef VERB
  ${If} $1 == '${OPEN_IMAGE}'
    DeleteRegValue SHCTX "${APPLICATION}\SupportedTypes" ".${ext}"
  ${EndIf}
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
  WriteRegStr SHCTX "${CLASS}\shell\open\command" "" '${OPEN_IMAGE}'
  WriteRegStr SHCTX "${APPLICATION}" "FriendlyAppName" "BlinkView"
  WriteRegStr SHCTX "${APPLICATION}\DefaultIcon" "" '"$INSTDIR\BlinkView.exe",0'
  WriteRegStr SHCTX "${APPLICATION}\shell\open\command" "" '${OPEN_IMAGE}'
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
  ReadRegStr $1 SHCTX "${APPLICATION}\shell\open\command" ""
  !insertmacro EachFormat RemoveType
  ${If} $1 == '${OPEN_IMAGE}'
    DeleteRegValue SHCTX "${APPLICATION}" "FriendlyAppName"
    DeleteRegValue SHCTX "${APPLICATION}\DefaultIcon" ""
    DeleteRegValue SHCTX "${APPLICATION}\shell\open\command" ""
    DeleteRegKey /ifempty SHCTX "${APPLICATION}\SupportedTypes"
    DeleteRegKey /ifempty SHCTX "${APPLICATION}\DefaultIcon"
    DeleteRegKey /ifempty SHCTX "${APPLICATION}\shell\open\command"
    DeleteRegKey /ifempty SHCTX "${APPLICATION}\shell\open"
    DeleteRegKey /ifempty SHCTX "${APPLICATION}\shell"
    DeleteRegKey /ifempty SHCTX "${APPLICATION}"
  ${EndIf}
  DeleteRegKey /ifempty SHCTX "${CAP}\FileAssociations"
  DeleteRegValue SHCTX "${CAP}" "ApplicationName"
  DeleteRegValue SHCTX "${CAP}" "ApplicationDescription"
  DeleteRegValue SHCTX "${CAP}" "ApplicationIcon"
  DeleteRegKey /ifempty SHCTX "${CAP}"
  DeleteRegKey /ifempty SHCTX "${REG}\BlinkView"
  ReadRegStr $0 SHCTX "${CLASS}\shell\open\command" ""
  ${If} $0 == '${OPEN_IMAGE}'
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
