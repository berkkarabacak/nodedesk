; What the NodeDesk setup does on top of the standard one. The texts of the
; standard one are in english.nsh.
;
; This file is read before the names of the app, its folders and the pages are
; known. What needs them is inside macros that the standard setup inserts later.

!include WinVer.nsh

VIAddVersionKey "CompanyName" "NodeDesk"

; The list of details would name every single file.
ShowInstDetails nevershow
ShowUninstDetails nevershow

!define MUI_CUSTOMFUNCTION_GUIINIT PreferUpdate
!define MUI_WELCOMEPAGE_TITLE "Welcome to NodeDesk"
!define MUI_WELCOMEPAGE_TEXT "See and control this PC from your phone or from another PC.$\r$\n$\r$\nClick Next to go on."
!define MUI_INSTFILESPAGE_ABORTHEADER_TEXT "NodeDesk was not installed"
!define MUI_INSTFILESPAGE_ABORTHEADER_SUBTEXT "$Problem"

; Otherwise a silent setup goes on without a file that it cannot write.
AllowSkipFiles off

; Why the setup stopped, for the page that says so
Var Problem
; How many running copies of NodeDesk the setup closed
Var Closed

; Closes everything that runs from this file and waits until it is gone. NodeDesk
; says goodbye to a connected device first. $0 is 0 if nothing is left.
!macro CloseProgram file
  StrCpy $0 0
  !insertmacro RestartManager_StartSession $R1
  ${If} $R1 != ""
    !insertmacro RestartManager_RegisterFile $R1 "${file}"
    System::Call 'RSTRTMGR::RmGetList(i $R1, *i .R2, *i 0, p 0, *i)'
    IntOp $Closed $Closed + $R2
    System::Call 'RSTRTMGR::RmShutdown(i $R1, i ${RmForceShutdown}, p 0) i .r0'
    !insertmacro RestartManager_EndSession $R1
  ${EndIf}
!macroend

; For each program that ${Locate} finds
Function CloseHelper
  Push $0
  !insertmacro CloseProgram $R9
  Pop $0
  Push "" ; go on
FunctionEnd

; NodeDesk kept this PC awake. If it fell asleep without NodeDesk, nobody could
; reach it any more. This holds until the part of the setup that asks has ended.
!macro StayAwake
  System::Call 'kernel32::SetThreadExecutionState(i 0x80000003)'
!macroend

; Somebody may be updating this PC from afar and must be able to come back.
!macro OpenAgain
  ${If} $Closed > 0
    nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "--background"
    Pop $0
    ${If} $0 <> 0
      Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --background'
    ${EndIf}
    ${If} ${Silent}
      ; Until NodeDesk keeps this PC awake again, this setup does.
      Sleep 30000
    ${EndIf}
    StrCpy $Closed 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  ; One click less: the last page follows by itself.
  !undef MUI_FINISHPAGE_NOAUTOCLOSE
  !define MUI_FINISHPAGE_TITLE "NodeDesk is ready"
  !define MUI_FINISHPAGE_TEXT "Open NodeDesk and sign in with Google. Do the same on your phone and on your other PCs. They find each other by themselves."
  !define MUI_FINISHPAGE_RUN_TEXT "Open NodeDesk"

  ; If a version is installed, a page offers two ways. Updating keeps everything
  ; and takes no second setup window, so it is chosen beforehand.
  Function PreferUpdate
    !insertmacro StayAwake
    ReadRegStr $0 HKCU "${UNINSTKEY}" "DisplayVersion"
    nsis_tauri_utils::SemverCompare "${VERSION}" $0
    Pop $0
    ; 1: this setup is newer
    ${If} $0 = 1
      StrCpy $ReinstallPageCheck 2
    ${EndIf}
  FunctionEnd

  Function .onInstFailed
    !insertmacro OpenAgain
  FunctionEnd

  ; Runs first, before the browser part of Windows is added where it is missing.
  Section
    ${IfNot} ${AtLeastBuild} 19041
    ${OrIfNot} ${RunningX64}
      StrCpy $Problem "It needs Windows 10 (64-bit, version 2004) or later."
      Abort
    ${EndIf}
    StrCpy $Problem "$(webview2AbortError)"
    SetDetailsPrint textonly
    DetailPrint "This can take a few minutes."
    SetDetailsPrint none
  SectionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; A copy in another folder would stay and keep starting with Windows.
  Call GetPreviousInstallLocation
  ${If} $PreviousInstallDir != ""
  ${AndIf} $PreviousInstallDir != $INSTDIR
  ${AndIf} ${FileExists} "$PreviousInstallDir\${MAINBINARYNAME}.exe"
    StrCpy $Problem "NodeDesk is already installed in another folder. Keep that folder, or remove NodeDesk first."
    Abort
  ${EndIf}
  ; Updates empty this folder, so it must not be one of the person.
  ${If} ${FileExists} "$INSTDIR\payload\*.*"
  ${AndIfNot} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
  ${AndIfNot} ${FileExists} "$INSTDIR\payload\Voice\*.*"
    StrCpy $Problem "This folder has its own folder named payload. Start the setup again and choose another folder."
    Abort
  ${EndIf}
  ; Half an update would leave this PC without a NodeDesk that starts.
  System::Call 'kernel32::GetDiskFreeSpaceExW(w "$INSTDIR", *l .r1, p 0, p 0) i .r0'
  System::Int64Op $1 / 1048576
  Pop $1
  ${If} $0 <> 0
  ${AndIf} $1 < 300
    StrCpy $Problem "There is not enough space on the disk. NodeDesk needs 300 MB."
    Abort
  ${EndIf}
  !insertmacro StayAwake
  !insertmacro CloseProgram "$INSTDIR\${MAINBINARYNAME}.exe"
  ${If} $0 = 0
    StrCpy $Problem "Some files could not be written. Start the setup again."
  ${Else}
    ; The standard setup looks as well. It asks, and stops if that does not help.
    StrCpy $Problem "$(failedToKillApp)"
  ${EndIf}
  ; Nothing of an older version may stay. The check makes sure that this really
  ; is the folder of NodeDesk, because a person can choose any.
  ${If} $0 = 0
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ; Something may hold this file back for a moment, for example a virus scanner.
    ; Without it NodeDesk would stay closed until somebody comes to this PC.
    SetFileAttributes "$INSTDIR\${MAINBINARYNAME}.exe" NORMAL
    ${For} $1 1 40
      ClearErrors
      FileOpen $2 "$INSTDIR\${MAINBINARYNAME}.exe" a
      ${IfNot} ${Errors}
        FileClose $2
        ${ExitFor}
      ${EndIf}
      Sleep 500
    ${Next}
    ${If} $1 > 40
      !insertmacro OpenAgain
      Abort
    ${EndIf}
    ${Locate} "$INSTDIR\payload" "/L=F /M=*.exe" "CloseHelper"
    RMDir /r "$INSTDIR\payload"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro OpenAgain
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CloseProgram "$INSTDIR\${MAINBINARYNAME}.exe"
  ${If} $0 = 0
    SetDetailsPrint none
  ${EndIf}
  ${If} $UpdateMode <> 1
    ; The entry in the menu of files and folders
    DeleteRegKey HKCU "Software\Classes\AllFilesystemObjects\shell\NodeDesk"
    DeleteRegKey HKCU "Software\Classes\AllFilesystemObjects\shell\NodeDesk 1"
    DeleteRegKey HKCU "Software\Classes\AllFilesystemObjects\shell\NodeDesk 2"
    DeleteRegKey HKCU "Software\Classes\AllFilesystemObjects\shell\NodeDesk 3"
  ${EndIf}
  ; The part for programs that run as administrator, if somebody has turned it on.
  ; Windows asks, because this folder belongs to the administrator.
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$PROGRAMFILES64\NodeDesk Guard\*.*"
    ; Takes both away with one approval
    ExecShellWait "runas" "$INSTDIR\payload\nodedesk-guard.exe" "gone" SW_HIDE
  ${ElseIf} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$PROGRAMFILES64\NodeDesk Admin\*.*"
    ExecShellWait "runas" "$INSTDIR\payload\nodedesk-admin.exe" "off" SW_HIDE
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; The key by which the other devices know this PC, what keeps it signed in, and the key for the helper
    System::Call 'advapi32::CredDeleteW(w "device-key.${BUNDLEID}", i 1, i 0)'
    System::Call 'advapi32::CredDeleteW(w "google-sign-in.${BUNDLEID}", i 1, i 0)'
    System::Call 'advapi32::CredDeleteW(w "helper-key.${BUNDLEID}", i 1, i 0)'
    System::Call 'advapi32::CredDeleteW(w "helper-key-openai.${BUNDLEID}", i 1, i 0)'
    System::Call 'advapi32::CredDeleteW(w "helper-key-google.${BUNDLEID}", i 1, i 0)'
    ; What version 1 kept there
    System::Call 'advapi32::CredDeleteW(w "host-access-code.${BUNDLEID}", i 1, i 0)'
    System::Call 'advapi32::CredDeleteW(w "sunshine-credentials.${BUNDLEID}", i 1, i 0)' ; names-ok: the name that version 1 gave this entry
    ; The window lets go of its files a moment after it was closed.
    ${If} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}"
      Sleep 2000
      RMDir /r "$LOCALAPPDATA\${BUNDLEID}"
    ${EndIf}
  ${EndIf}
!macroend
