Unicode true
RequestExecutionLevel user
ManifestSupportedOS all
Name "StatWisp"
OutFile "..\target\dist\StatWisp-${AppVersion}-windows-x86_64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\StatWisp"
SetCompressor /SOLID lzma
SetCompressorDictSize 16
AllowSkipFiles off

!include "x64.nsh"
!include "LogicLib.nsh"

; Keep the per-user registration and custom path from Inno Setup.
!define UninstallKey "Software\Microsoft\Windows\CurrentVersion\Uninstall\StatWisp_is1"
Var PreviousDir

Page directory SelectDirectory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Function .onInit
    ${Unless} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "StatWisp requires 64-bit Windows." /SD IDOK
        Abort
    ${EndUnless}
    SetRegView 64
    ReadRegStr $0 HKCU "${UninstallKey}" "InstallLocation"
    ${If} $0 != ""
    ${AndIf} ${FileExists} "$0\statwisp.exe"
        GetFullPathName $PreviousDir "$0"
        StrCpy $INSTDIR "$PreviousDir"
    ${EndIf}
FunctionEnd

Function SelectDirectory
    ${If} $PreviousDir != ""
        Abort
    ${EndIf}
FunctionEnd

Section "StatWisp"
    ClearErrors
    SetOutPath "$INSTDIR"
    File "..\target\release\statwisp.exe"
    File "..\LICENSE"
    CreateShortcut "$SMPROGRAMS\StatWisp.lnk" "$INSTDIR\statwisp.exe"
    ${If} ${Errors}
        Abort "Could not install StatWisp. Close the running application and try again."
    ${EndIf}

    ; An in-place upgrade keeps the original uninstaller for the same two files.
    ReadRegStr $0 HKCU "${UninstallKey}" "Inno Setup: App Path"
    ${If} $PreviousDir == ""
    ${OrIf} $0 == ""
    ${OrIfNot} ${FileExists} "$INSTDIR\unins000.exe"
        ClearErrors
        WriteUninstaller "$INSTDIR\Uninstall StatWisp.exe"
        WriteRegStr HKCU "${UninstallKey}" "UninstallString" '"$INSTDIR\Uninstall StatWisp.exe"'
        WriteRegStr HKCU "${UninstallKey}" "QuietUninstallString" '"$INSTDIR\Uninstall StatWisp.exe" /S'
    ${EndIf}
    WriteRegStr HKCU "${UninstallKey}" "DisplayName" "StatWisp"
    WriteRegStr HKCU "${UninstallKey}" "DisplayVersion" "${AppVersion}"
    WriteRegStr HKCU "${UninstallKey}" "DisplayIcon" "$INSTDIR\statwisp.exe"
    WriteRegStr HKCU "${UninstallKey}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UninstallKey}" "Publisher" "StatWisp"
    WriteRegStr HKCU "${UninstallKey}" "URLInfoAbout" "https://github.com/yilong-musk/statwisp"
    WriteRegDWORD HKCU "${UninstallKey}" "NoModify" 1
    WriteRegDWORD HKCU "${UninstallKey}" "NoRepair" 1
    ${If} ${Errors}
        Abort "Could not register the StatWisp installation."
    ${EndIf}
SectionEnd

Section "Uninstall"
    SetRegView 64
    Delete "$INSTDIR\statwisp.exe"
    ${If} ${Errors}
        Abort "Close StatWisp before uninstalling."
    ${EndIf}
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Uninstall StatWisp.exe"
    Delete "$SMPROGRAMS\StatWisp.lnk"
    DeleteRegKey HKCU "${UninstallKey}"
    RMDir "$INSTDIR"
SectionEnd
