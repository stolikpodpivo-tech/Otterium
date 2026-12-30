; Otterium installer hooks:
;  - an "Uninstall" shortcut next to the app in the Start menu;
;  - registration as a web browser (links, pages, PDF, pictures) for the current user, so Otterium shows up
;    in Settings > Apps > Default apps (the browser also refreshes this on start);
;  - removal of that registration on uninstall.
!macro NSIS_HOOK_POSTINSTALL
  CreateShortCut "$SMPROGRAMS\$AppStartMenuFolder\Удалить Otterium.lnk" "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "Software\Classes\OtteriumHTML" "" "Otterium HTML Document"
  WriteRegStr HKCU "Software\Classes\OtteriumHTML" "FriendlyTypeName" "Otterium HTML Document"
  WriteRegStr HKCU "Software\Classes\OtteriumHTML\Application" "ApplicationName" "Otterium"
  WriteRegStr HKCU "Software\Classes\OtteriumHTML\Application" "ApplicationIcon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "Software\Classes\OtteriumHTML\Application" "ApplicationCompany" "Silentium"
  WriteRegStr HKCU "Software\Classes\OtteriumHTML\DefaultIcon" "" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "Software\Classes\OtteriumHTML\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'

  WriteRegStr HKCU "Software\Classes\OtteriumPDF" "" "Otterium PDF Document"
  WriteRegStr HKCU "Software\Classes\OtteriumPDF" "FriendlyTypeName" "Otterium PDF Document"
  WriteRegStr HKCU "Software\Classes\OtteriumPDF\Application" "ApplicationName" "Otterium"
  WriteRegStr HKCU "Software\Classes\OtteriumPDF\Application" "ApplicationIcon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "Software\Classes\OtteriumPDF\Application" "ApplicationCompany" "Silentium"
  WriteRegStr HKCU "Software\Classes\OtteriumPDF\DefaultIcon" "" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "Software\Classes\OtteriumPDF\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'

  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium" "" "Otterium"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\DefaultIcon" "" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe"'
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities" "ApplicationName" "Otterium"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities" "ApplicationIcon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities" "ApplicationDescription" "Otterium — fast, private browser"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\StartMenu" "StartMenuInternet" "Otterium"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\URLAssociations" "http" "OtteriumHTML"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\URLAssociations" "https" "OtteriumHTML"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".avif" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.avif\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".htm" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.htm\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".html" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.html\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".pdf" "OtteriumPDF"
  WriteRegStr HKCU "Software\Classes\.pdf\OpenWithProgids" "OtteriumPDF" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".shtml" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.shtml\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".svg" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.svg\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".webp" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.webp\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".xht" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.xht\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\Otterium\Capabilities\FileAssociations" ".xhtml" "OtteriumHTML"
  WriteRegStr HKCU "Software\Classes\.xhtml\OpenWithProgids" "OtteriumHTML" ""
  WriteRegStr HKCU "Software\RegisteredApplications" "Otterium" "Software\Clients\StartMenuInternet\Otterium\Capabilities"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$SMPROGRAMS\$AppStartMenuFolder\Удалить Otterium.lnk"

  DeleteRegValue HKCU "Software\RegisteredApplications" "Otterium"
  DeleteRegKey HKCU "Software\Clients\StartMenuInternet\Otterium"
  DeleteRegKey HKCU "Software\Classes\OtteriumHTML"
  DeleteRegKey HKCU "Software\Classes\OtteriumPDF"
  DeleteRegValue HKCU "Software\Classes\.avif\OpenWithProgids" "OtteriumHTML"
  DeleteRegValue HKCU "Software\Classes\.htm\OpenWithProgids" "OtteriumHTML"
  DeleteRegValue HKCU "Software\Classes\.html\OpenWithProgids" "OtteriumHTML"
  DeleteRegValue HKCU "Software\Classes\.pdf\OpenWithProgids" "OtteriumPDF"
  DeleteRegValue HKCU "Software\Classes\.shtml\OpenWithProgids" "OtteriumHTML"
  DeleteRegValue HKCU "Software\Classes\.svg\OpenWithProgids" "OtteriumHTML"
  DeleteRegValue HKCU "Software\Classes\.webp\OpenWithProgids" "OtteriumHTML"
  DeleteRegValue HKCU "Software\Classes\.xht\OpenWithProgids" "OtteriumHTML"
  DeleteRegValue HKCU "Software\Classes\.xhtml\OpenWithProgids" "OtteriumHTML"
!macroend
