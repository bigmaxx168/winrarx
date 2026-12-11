; WinrarX installer (NSIS 3).
;
; Two flavours come out of this script:
;
;   per-user (default)  installs to %LOCALAPPDATA%\Programs\WinrarX, writes
;                       everything under HKCU, needs no elevation, and makes
;                       WinrarX the default handler for the selected types for
;                       the current user.
;   machine (/DMACHINE) installs to %ProgramFiles%\WinrarX, writes under HKLM,
;                       needs elevation, and shares the program between users.
;
; Build with:
;   makensis /DVERSION=1.0.0 /DSRCDIR=<release dir> /DICON=<ico> \
;            /DOUTFILE=<setup.exe> installer\winrarx.nsi
;   makensis /DMACHINE ... (same defines) for the machine installer

Unicode true
SetCompressor /SOLID lzma
SetCompressorDictSize 32

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
    !define VERSION "1.0.0"
!endif
!ifndef SRCDIR
    !define SRCDIR "..\target\x86_64-pc-windows-gnu\release"
!endif
!ifndef ICON
    !define ICON "..\assets\winrarx.ico"
!endif

!define APP_NAME "WinrarX"
!define APP_TITLE "WinrarX - Archive Manager in Rust"
!define APP_EXE "WinrarX.exe"
!define APP_KEY "Software\WinrarX"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\WinrarX"

!ifdef MACHINE
    !define SCOPE "Machine"
    RequestExecutionLevel admin
    InstallDir "$PROGRAMFILES64\${APP_NAME}"
    !define SHELLVAR all
    !define REGROOT HKLM
    !ifndef OUTFILE
        !define OUTFILE "..\dist\WinrarX-Setup-${VERSION}-machine.exe"
    !endif
!else
    !define SCOPE "User"
    RequestExecutionLevel user
    InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
    !define SHELLVAR current
    !define REGROOT HKCU
    !ifndef OUTFILE
        !define OUTFILE "..\dist\WinrarX-Setup-${VERSION}.exe"
    !endif
!endif

Name "${APP_TITLE} ${VERSION} (${SCOPE})"
OutFile "${OUTFILE}"
InstallDirRegKey ${REGROOT} "${APP_KEY}" "InstallDir"
BrandingText "${APP_TITLE} ${VERSION}"

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APP_TITLE}"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Open Default apps to make ${APP_TITLE} the default (recommended on Windows 11 24H2 and later)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION OpenDefaultApps

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_TITLE}"
VIAddVersionKey "FileDescription" "${APP_TITLE} setup"
VIAddVersionKey "FileVersion" "${VERSION}.0"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Free software"

; ---------------------------------------------------------------- file types

!macro RegisterProgId EXT PROGID DESC
    WriteRegStr ${REGROOT} "Software\Classes\${PROGID}" "" "${DESC}"
    WriteRegStr ${REGROOT} "Software\Classes\${PROGID}" "FriendlyTypeName" "${DESC}"
    WriteRegStr ${REGROOT} "Software\Classes\${PROGID}\DefaultIcon" "" "$INSTDIR\${APP_EXE},0"
    WriteRegStr ${REGROOT} "Software\Classes\${PROGID}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
    WriteRegStr ${REGROOT} "Software\Classes\.${EXT}\OpenWithProgids" "${PROGID}" ""
    WriteRegStr ${REGROOT} "${APP_KEY}\Capabilities\FileAssociations" ".${EXT}" "${PROGID}"
    WriteRegStr ${REGROOT} "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".${EXT}" ""
!macroend

!macro UnregisterProgId EXT PROGID
    DeleteRegKey ${REGROOT} "Software\Classes\${PROGID}"
    DeleteRegValue ${REGROOT} "Software\Classes\.${EXT}\OpenWithProgids" "${PROGID}"
    DeleteRegKey /ifempty ${REGROOT} "Software\Classes\.${EXT}\OpenWithProgids"
!macroend

; Removes the default only when it still points at WinrarX, so an association
; the user picked later in Default Apps survives the uninstall.
!macro ClearUserDefault EXT PROGID
    ReadRegStr $0 HKCU "Software\Classes\.${EXT}" ""
    ${If} $0 == "${PROGID}"
        DeleteRegValue HKCU "Software\Classes\.${EXT}" ""
    ${EndIf}
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.${EXT}\UserChoice" "ProgId"
    ${If} $0 == "${PROGID}"
        DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.${EXT}\UserChoice"
    ${EndIf}
    DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}"
!macroend

; ---------------------------------------------------------------- install

Section "WinrarX program" SEC_CORE
    SectionIn RO
    SetShellVarContext ${SHELLVAR}
    SetRegView 64
    SetOutPath "$INSTDIR"

    ; Close a running copy so the exe can be replaced.
    IfSilent close_app
    MessageBox MB_YESNO|MB_ICONQUESTION \
        "${APP_NAME} is running. Close it and continue?" \
        /SD IDYES IDYES close_app IDNO cancel_install

    cancel_install:
    Abort

    close_app:
    nsExec::Exec 'taskkill /F /IM ${APP_EXE}'
    Sleep 300

    File "${SRCDIR}\${APP_EXE}"
    File "..\README.md"

    WriteUninstaller "$INSTDIR\Uninstall.exe"

    WriteRegStr ${REGROOT} "${APP_KEY}" "InstallDir" "$INSTDIR"
    WriteRegStr ${REGROOT} "${APP_KEY}" "Version" "${VERSION}"
    WriteRegStr ${REGROOT} "${APP_KEY}\Capabilities" "ApplicationName" "${APP_TITLE}"
    WriteRegStr ${REGROOT} "${APP_KEY}\Capabilities" "ApplicationDescription" \
        "Archive manager for ZIP, RAR, 7z, TAR and GZip files"
    WriteRegStr ${REGROOT} "${APP_KEY}\Capabilities" "ApplicationIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr ${REGROOT} "Software\RegisteredApplications" "${APP_NAME}" "${APP_KEY}\Capabilities"

    ; "Open with" entry, also used when the exe is dropped on a file.
    WriteRegStr ${REGROOT} "Software\Classes\Applications\${APP_EXE}" "FriendlyAppName" "${APP_TITLE}"
    WriteRegStr ${REGROOT} "Software\Classes\Applications\${APP_EXE}\DefaultIcon" "" "$INSTDIR\${APP_EXE},0"
    WriteRegStr ${REGROOT} "Software\Classes\Applications\${APP_EXE}\shell\open\command" "" \
        '"$INSTDIR\${APP_EXE}" "%1"'
    WriteRegStr ${REGROOT} "Software\Classes\Applications\${APP_EXE}\shell\open" "FriendlyAppName" "${APP_TITLE}"

    WriteRegStr ${REGROOT} "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}" "" \
        "$INSTDIR\${APP_EXE}"
    WriteRegStr ${REGROOT} "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}" "Path" "$INSTDIR"

    WriteRegStr ${REGROOT} "${UNINST_KEY}" "DisplayName" "${APP_TITLE} ${VERSION}"
    WriteRegStr ${REGROOT} "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr ${REGROOT} "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr ${REGROOT} "${UNINST_KEY}" "Publisher" "${APP_NAME}"
    WriteRegStr ${REGROOT} "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr ${REGROOT} "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr ${REGROOT} "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD ${REGROOT} "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD ${REGROOT} "${UNINST_KEY}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD ${REGROOT} "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start menu and desktop shortcuts" SEC_SHORTCUTS
    SetShellVarContext ${SHELLVAR}
    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"
    CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"
SectionEnd

Section "Register archive file types" SEC_TYPES
    SetRegView 64
    !insertmacro RegisterProgId "zip" "WinrarX.zip" "ZIP archive"
    !insertmacro RegisterProgId "rar" "WinrarX.rar" "RAR archive"
    !insertmacro RegisterProgId "7z" "WinrarX.7z" "7z archive"
    !insertmacro RegisterProgId "tar" "WinrarX.tar" "TAR archive"
    !insertmacro RegisterProgId "gz" "WinrarX.gz" "GZip archive"
    !insertmacro RegisterProgId "tgz" "WinrarX.tgz" "Compressed TAR archive"

    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Open archives with WinrarX by default" SEC_DEFAULT
    SetRegView 64
    ; The program writes the per-user defaults itself: the ProgId entries and,
    ; on builds that still validate it, the Explorer UserChoice key with its
    ; hash. Windows 11 24H2 ignores that key, so the finish page offers the
    ; Default apps page where one click covers every type.
    nsExec::Exec '"$INSTDIR\${APP_EXE}" --associate'
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SEC_CORE} "The WinrarX program and uninstaller."
    !insertmacro MUI_DESCRIPTION_TEXT ${SEC_SHORTCUTS} "Shortcuts in the start menu and on the desktop."
    !insertmacro MUI_DESCRIPTION_TEXT ${SEC_TYPES} "Adds WinrarX to the Windows 'Open with' list for ZIP, RAR, 7z, TAR and GZip archives."
    !insertmacro MUI_DESCRIPTION_TEXT ${SEC_DEFAULT} "Sets WinrarX as the default handler for those archive types for the current user where Windows allows it; on Windows 11 24H2 and later, confirm once in Default apps."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Finish page action: open the Windows Default apps page filtered to WinrarX,
; where one click makes it the default for every type it supports.
Function OpenDefaultApps
!ifdef MACHINE
    ExecShell "open" "ms-settings:defaultapps?registeredAppMachine=${APP_NAME}"
!else
    ExecShell "open" "ms-settings:defaultapps?registeredAppUser=${APP_NAME}"
!endif
FunctionEnd

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "${APP_NAME} requires 64-bit Windows."
        Abort
    ${EndIf}
    SetRegView 64
FunctionEnd

Function un.onInit
    SetRegView 64
FunctionEnd

; ---------------------------------------------------------------- uninstall

Section "Uninstall"
    SetShellVarContext ${SHELLVAR}
    SetRegView 64

    nsExec::Exec 'taskkill /F /IM ${APP_EXE}'
    Sleep 300

    ; Let the program drop its own per-user entries while it still exists.
    nsExec::Exec '"$INSTDIR\${APP_EXE}" --unassociate'

    !insertmacro ClearUserDefault "zip" "WinrarX.zip"
    !insertmacro ClearUserDefault "rar" "WinrarX.rar"
    !insertmacro ClearUserDefault "7z" "WinrarX.7z"
    !insertmacro ClearUserDefault "tar" "WinrarX.tar"
    !insertmacro ClearUserDefault "gz" "WinrarX.gz"
    !insertmacro ClearUserDefault "tgz" "WinrarX.tgz"

    !insertmacro UnregisterProgId "zip" "WinrarX.zip"
    !insertmacro UnregisterProgId "rar" "WinrarX.rar"
    !insertmacro UnregisterProgId "7z" "WinrarX.7z"
    !insertmacro UnregisterProgId "tar" "WinrarX.tar"
    !insertmacro UnregisterProgId "gz" "WinrarX.gz"
    !insertmacro UnregisterProgId "tgz" "WinrarX.tgz"

    DeleteRegKey ${REGROOT} "Software\Classes\Applications\${APP_EXE}"
    DeleteRegKey ${REGROOT} "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}"
    DeleteRegValue ${REGROOT} "Software\RegisteredApplications" "${APP_NAME}"
    DeleteRegKey ${REGROOT} "${APP_KEY}"
    DeleteRegKey ${REGROOT} "${UNINST_KEY}"

    Delete "$DESKTOP\${APP_NAME}.lnk"
    Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
    Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
    RMDir "$SMPROGRAMS\${APP_NAME}"

    Delete "$INSTDIR\${APP_EXE}"
    Delete "$INSTDIR\README.md"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"

    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

