; SkyfSnap per-user installer. No administrator rights needed.
;   makensis /DVERSION=x.y.z /DEXE=path\to\skyfSnap.exe /DOUTFILE=path\to\setup.exe skyfSnap.nsi

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS Win10

!include "MUI2.nsh"
!include "Sections.nsh"
!include "x64.nsh"

!define NAME "SkyfSnap"
!define EXE_NAME "skyfSnap.exe"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define SS_KEY "Software\Microsoft\Windows\CurrentVersion\App Paths\ss.exe"
!define UNINSTALL_ROOT "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define UNINSTALL_KEY "${UNINSTALL_ROOT}\SkyfSnap"
; Versions up to 0.1.2 used Inno Setup, which left its own uninstall entry.
!define INNO_KEY "${UNINSTALL_ROOT}\{8F5E3B4A-91D2-4C7A-B62E-5A91C8D3E41F}_is1"

Name "${NAME}"
BrandingText "${NAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\skyfSnap"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${NAME} Setup"
VIAddVersionKey "CompanyName" "@skyf.vn"
VIAddVersionKey "LegalCopyright" "Copyright (C) 2027 @skyf.vn"

!define MUI_ICON "..\..\assets\skyfSnap.ico"
!define MUI_UNICON "..\..\assets\skyfSnap.ico"
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

LangString T_AUTOSTART ${LANG_ENGLISH} "Start with Windows"
LangString T_AUTOSTART ${LANG_VIETNAMESE} "Khởi động cùng Windows"
LangString T_DESKTOP ${LANG_ENGLISH} "Desktop shortcut"
LangString T_DESKTOP ${LANG_VIETNAMESE} "Lối tắt trên màn hình"
LangString T_X64 ${LANG_ENGLISH} "SkyfSnap needs 64-bit Windows 10 or later."
LangString T_X64 ${LANG_VIETNAMESE} "SkyfSnap cần Windows 10 trở lên, bản 64-bit."
LangString T_BUSY ${LANG_ENGLISH} "SkyfSnap is still running. Quit it from the tray icon, then try again."
LangString T_BUSY ${LANG_VIETNAMESE} "SkyfSnap vẫn đang chạy. Hãy thoát app ở khay hệ thống rồi thử lại."
LangString T_READY ${LANG_ENGLISH} "SkyfSnap is running. Press PrintScreen to capture."
LangString T_READY ${LANG_VIETNAMESE} "SkyfSnap đang chạy. Bấm PrintScreen để chụp."

; Ask a running copy to quit and wait until its file can be replaced.
!macro QUIT_APP un
Function ${un}QuitApp
  IfFileExists "$INSTDIR\${EXE_NAME}" 0 done
  ExecWait '"$INSTDIR\${EXE_NAME}" --quit'
  StrCpy $1 0
  retry:
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE_NAME}" a
    IfErrors 0 free
    Sleep 250
    IntOp $1 $1 + 1
    IntCmp $1 40 0 retry
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(T_BUSY)" /SD IDOK
    SetErrorLevel 2
    Quit
  free:
    FileClose $0
  done:
FunctionEnd
!macroend
!insertmacro QUIT_APP ""
!insertmacro QUIT_APP "un."

Section "${NAME}" SEC_APP
  SectionIn RO
  Call QuitApp
  SetOutPath "$INSTDIR"
  File "/oname=${EXE_NAME}" "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\SkyfSnap (ss).lnk" "$INSTDIR\${EXE_NAME}"
  WriteRegStr HKCU "${SS_KEY}" "" "$INSTDIR\${EXE_NAME}"
  WriteRegStr HKCU "${SS_KEY}" "Path" "$INSTDIR"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "@skyf.vn"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://skyf.vn"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  SectionGetSize ${SEC_APP} $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0

  ; Replace the Inno Setup uninstaller so the app is listed once.
  DeleteRegKey HKCU "${INNO_KEY}"
  Delete "$INSTDIR\unins000.exe"
  Delete "$INSTDIR\unins000.dat"
SectionEnd

Section "$(T_AUTOSTART)" SEC_AUTOSTART
SectionEnd

Section /o "$(T_DESKTOP)" SEC_DESKTOP
  CreateShortcut "$DESKTOP\SkyfSnap.lnk" "$INSTDIR\${EXE_NAME}"
SectionEnd

Section -Finish
  ${If} ${SectionIsSelected} ${SEC_AUTOSTART}
    WriteRegStr HKCU "${RUN_KEY}" "skyfSnap" '"$INSTDIR\${EXE_NAME}" --background'
  ${Else}
    DeleteRegValue HKCU "${RUN_KEY}" "skyfSnap"
  ${EndIf}
  Exec '"$INSTDIR\${EXE_NAME}" --background'
  DetailPrint "$(T_READY)"
SectionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(T_X64)" /SD IDOK
    Abort
  ${EndIf}
  ; An update keeps the current start-with-Windows choice.
  ${If} ${FileExists} "$INSTDIR\${EXE_NAME}"
    ReadRegStr $0 HKCU "${RUN_KEY}" "skyfSnap"
    ${If} $0 == ""
      !insertmacro UnselectSection ${SEC_AUTOSTART}
    ${EndIf}
  ${EndIf}
FunctionEnd

; Settings in %APPDATA%\skyfSnap and saved pictures are left alone.
Section "Uninstall"
  Call un.QuitApp
  ExecWait '"$INSTDIR\${EXE_NAME}" --unregister-alias'
  DeleteRegValue HKCU "${RUN_KEY}" "skyfSnap"
  DeleteRegKey HKCU "${SS_KEY}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  Delete "$SMPROGRAMS\SkyfSnap (ss).lnk"
  Delete "$DESKTOP\SkyfSnap.lnk"
  Delete "$INSTDIR\${EXE_NAME}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
