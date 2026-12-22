; Per-user installer for a cross-compiled build (no admin rights needed).
; makensis -DBIN=<folder with browser.exe and WebView2Loader.dll> -DOUT=<setup.exe> windows.nsi
Unicode true
!include MUI2.nsh
!define APP "Browser"
!define VERSION "0.3.0"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Browser"
!define WV2 "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Browser"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${APP}"
VIAddVersionKey FileDescription "${APP} setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""

!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\browser.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section
  SetOutPath "$INSTDIR"
  ClearErrors
  File "${BIN}\browser.exe"
  File "${BIN}\WebView2Loader.dll"
  IfErrors 0 +3
    MessageBox MB_ICONSTOP "Close Browser, then run this installer again." /SD IDOK
    Abort
  ; Clean up the earlier version, which was called Pane. Settings are kept.
  Delete "$LOCALAPPDATA\Programs\Pane\pane.exe"
  Delete "$LOCALAPPDATA\Programs\Pane\WebView2Loader.dll"
  Delete "$LOCALAPPDATA\Programs\Pane\uninstall.exe"
  RMDir "$LOCALAPPDATA\Programs\Pane"
  Delete "$SMPROGRAMS\Pane.lnk"
  Delete "$DESKTOP\Pane.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pane"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Browser.lnk" "$INSTDIR\browser.exe"
  CreateShortcut "$DESKTOP\Browser.lnk" "$INSTDIR\browser.exe"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\browser.exe"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'

  ; Windows 11 and updated Windows 10 already have the WebView2 runtime.
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WV2}" "pv"
  StrCmp $0 "" 0 done
  ReadRegStr $0 HKCU "Software\${WV2}" "pv"
  StrCmp $0 "" 0 done
    MessageBox MB_YESNO|MB_ICONINFORMATION "Browser needs Microsoft's free WebView2 runtime, which this PC doesn't have. Open the download page?" /SD IDNO IDNO done
    ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/consumer/"
  done:
SectionEnd

Section Uninstall
  Delete "$INSTDIR\browser.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Browser.lnk"
  Delete "$DESKTOP\Browser.lnk"
  DeleteRegKey HKCU "${UNINST}"
SectionEnd
