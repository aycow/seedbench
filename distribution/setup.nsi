Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SeedBench"
!define PRODUCT "SeedBench"
!define MUI_ICON "..\desktop\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\desktop\src-tauri\icons\icon.ico"
Name "SeedBench"
Caption "SeedBench @VERSION@ Setup"
OutFile "@OUTPUT@"
InstallDir "$LOCALAPPDATA\Programs\SeedBench"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID zlib
VIProductVersion "@TUPLE@"
VIAddVersionKey "FileDescription" "SeedBench Setup"
VIAddVersionKey "ProductName" "SeedBench"
VIAddVersionKey "FileVersion" "@VERSION@"
VIAddVersionKey "ProductVersion" "@VERSION@"
VIAddVersionKey "LegalCopyright" "SeedBench contributors"
!include "nsDialogs.nsh"
!define MUI_FINISHPAGE_RUN_TEXT "Launch SeedBench"
!define MUI_FINISHPAGE_TEXT "Open Gain && Bypass and wait for Ready. Press F5 to run the ARM firmware, then F7 and F8 to switch the Signal LED off and on."
Var Mode
Var Folder
Var Dialog
!define MUI_FINISHPAGE_RUN "$INSTDIR\SeedBench.exe"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopLink
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
Page custom Welcome LeaveWelcome
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function Welcome
  !insertmacro MUI_HEADER_TEXT "SeedBench  @VERSION@" "Test embedded audio firmware on your computer."
  nsDialogs::Create 1018
  Pop $Dialog
  SetCtlColors $Dialog FFFFFF 10181D
  ${NSD_CreateLabel} 8u 7u 282u 12u "WINDOWS x64     /     CURRENT USER     /     UNSIGNED ALPHA"
  Pop $0
  SetCtlColors $0 58E1C9 10181D
  ${NSD_CreateLabel} 8u 23u 282u 35u "Setup needs @MINMIB@ MiB free and downloads up to 124 MiB over the internet. Install authorizes downloads from Renode on GitHub (111.3 MiB), Python.org (11.4 MiB) and Capstone on PyPI (1.2 MiB)."
  Pop $0
  SetCtlColors $0 FFFFFF 10181D
  ${NSD_CreateLabel} 8u 61u 282u 20u "SoftFloat 2b requires responsibility for losses and effective indemnification. Review the conditions before installing."
  Pop $0
  SetCtlColors $0 FFFFFF 10181D
  ${NSD_CreateButton} 8u 84u 147u 16u "Review versions and licenses"
  Pop $0
  ${NSD_OnClick} $0 Terms
  ${NSD_CreateLabel} 8u 106u 282u 10u "Choose an empty folder or your current SeedBench location"
  Pop $0
  SetCtlColors $0 58E1C9 10181D
  ${NSD_CreateDirRequest} 8u 119u 222u 14u "$INSTDIR"
  Pop $Folder
  ${NSD_CreateBrowseButton} 234u 118u 55u 16u "Browse..."
  Pop $0
  ${NSD_OnClick} $0 Browse
  nsDialogs::Show
FunctionEnd
Function Browse
  Pop $0
  nsDialogs::SelectFolderDialog "SeedBench location" "$INSTDIR"
  Pop $0
  StrCmp $0 error +2
  ${NSD_SetText} $Folder "$0"
FunctionEnd
Function Terms
  Pop $0
  InitPluginsDir
  File /oname=$PLUGINSDIR\SeedBench-terms.txt "@TERMS@"
  ExecShell "open" "$PLUGINSDIR\SeedBench-terms.txt"
FunctionEnd
Function LeaveWelcome
  ${NSD_GetText} $Folder $INSTDIR
  Call ValidatePath
FunctionEnd
Function ValidatePath
  StrLen $0 $INSTDIR
  StrCpy $2 $INSTDIR 2 1
  StrCmp $2 ":\" 0 bad
  IntCmp $0 150 valid 0 bad
  IntCmp $0 3 bad bad valid
bad:
  SetErrorLevel 15
  MessageBox MB_ICONSTOP "Choose a local folder below a drive root, up to 150 characters." /SD IDOK
  Abort
valid:
FunctionEnd
Function .onInit
  SetShellVarContext current
  StrCpy $Mode ""
  IfSilent 0 ready
  ${GetParameters} $2
  ClearErrors
  ${GetOptions} $2 "/REMOVE" $3
  IfErrors checkInstall
  StrCmp $2 "/S /REMOVE" remove
  StrCmp $2 "/REMOVE" remove
  SetErrorLevel 12
  Abort
remove:
  StrCpy $Mode "remove"
  Goto ready
checkInstall:
  ClearErrors
  ${GetOptions} $2 "/OFFLINE" $3
  IfErrors online
  StrCpy $Mode "quiet offline"
  Goto ready
online:
  ClearErrors
  ${GetOptions} $2 "/ACQUIRE" $3
  IfErrors 0 +3
  SetErrorLevel 10
  Abort
  StrCpy $Mode "quiet"
ready:
  ${If} ${RunningX64}
  ${Else}
    MessageBox MB_ICONSTOP "This package requires Windows x64." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd
!macro MakeLink kind folder
  ; Do not replace existing shortcuts, even in a fresh install.
  IfFileExists "${folder}\SeedBench.lnk" linkDone${kind}
  ClearErrors
  CreateShortCut "${folder}\SeedBench.lnk" "$INSTDIR\SeedBench.exe"
  IfErrors linkDone${kind}
  GetFileTime "${folder}\SeedBench.lnk" $4 $5
  IfErrors linkDone${kind}
  WriteRegStr HKCU "${KEY}" "${kind}Stamp" "$4-$5"
linkDone${kind}:
!macroend
!macro RemoveLink kind folder
  ClearErrors
  ReadRegStr $3 HKCU "${KEY}" "${kind}Stamp"
  IfErrors linkDone${kind}
  GetFileTime "${folder}\SeedBench.lnk" $4 $5
  IfErrors linkDone${kind}
  StrCmp $3 "$4-$5" 0 linkDone${kind}
  Delete "${folder}\SeedBench.lnk"
  IfFileExists "${folder}\SeedBench.lnk" removalFailed
linkDone${kind}:
!macroend
Function DesktopLink
  !insertmacro MakeLink Desktop "$DESKTOP"
FunctionEnd

!macro ClearOwned folder
@DELETE@
  RMDir "${folder}"
!macroend

!macro CheckWorker path
  ; A worker can exit a little before Windows releases its image. Bound
  ; the wait, then refuse the operation if the file is still in use.
  ${If} ${FileExists} "$INSTDIR\${path}"
    Push $R9
    StrCpy $R9 20
    ${Do}
      System::Call 'kernel32::CreateFileW(w "$INSTDIR\${path}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r4'
      ${If} $4 != -1
        System::Call 'kernel32::CloseHandle(p r4)'
        ${ExitDo}
      ${EndIf}
      IntOp $R9 $R9 - 1
      ${If} $R9 == 0
        Pop $R9
        SetErrorLevel 19
        MessageBox MB_ICONSTOP "Close SeedBench and its workers, check permissions and retry." /SD IDOK
        Abort
      ${EndIf}
      Sleep 150
    ${Loop}
    Pop $R9
  ${EndIf}
!macroend

!macro RestoreValue name previous
  StrCmp "${previous}" "" 0 +3
  DeleteRegValue HKCU "${KEY}" "${name}"
  Goto +2
  WriteRegStr HKCU "${KEY}" "${name}" "${previous}"
!macroend

Section "SeedBench"
  ; Run the matching uninstaller in a private directory. _?= must be
  ; last and unquoted. It disables the asynchronous NSIS self-copy.
  StrCmp $Mode "remove" 0 installing
  ReadRegStr $INSTDIR HKCU "${KEY}" "InstallLocation"
  StrCmp $INSTDIR "" absent
  ReadRegStr $0 HKCU "${KEY}" "RemovalPlan"
  StrCmp $0 "@PLAN@" 0 mismatch
  Call ValidatePath
  InitPluginsDir
  ClearErrors
  WriteUninstaller "$PLUGINSDIR\Remove.exe"
  IfErrors incomplete
  ExecWait '"$PLUGINSDIR\Remove.exe" /S _?=$INSTDIR' $0
  IfErrors incomplete
  StrCmp $0 0 verifyRemoval
  SetErrorLevel $0
  Abort
verifyRemoval:
  ReadRegStr $1 HKCU "${KEY}" "InstallLocation"
  StrCmp $1 "" 0 incomplete
  IfFileExists "$INSTDIR\Uninstall.exe" incomplete
  IfFileExists "$INSTDIR\SeedBench.exe" incomplete
  SetErrorLevel 0
  Goto done
absent:
  SetErrorLevel 3
  Abort
mismatch:
  SetErrorLevel 12
  Abort
incomplete:
  SetErrorLevel 13
  Abort
installing:
  Call ValidatePath
  ; Keep one private copy for both the preflight and staged acquisition.
  InitPluginsDir
  ClearErrors
  Call PrepareHelper
  IfErrors inaccessible
  ReadRegStr $1 HKCU "${KEY}" "InstallLocation"
  StrCmp $1 "$INSTDIR" upgrade checkfresh
checkfresh:
  StrCmp $1 "" +4
  SetErrorLevel 17
  MessageBox MB_ICONSTOP "Uninstall the previous copy before changing its location." /SD IDOK
  Abort
  IfFileExists "$INSTDIR\.incoming\*.*" interrupted
  IfFileExists "$INSTDIR\.previous\*.*" interrupted
  IfFileExists "$INSTDIR\*.*" 0 begin
  System::Call 'shlwapi::PathIsDirectoryEmptyW(w "$INSTDIR") i.r0'
  StrCmp $0 1 begin
  ClearErrors
  ExecWait '"$PLUGINSDIR\Acquire.exe" --guides-only "$INSTDIR"' $0
  IfErrors occupied
  StrCmp $0 0 begin
occupied:
  SetErrorLevel 16
  MessageBox MB_ICONSTOP "Choose a new empty folder. Existing files were left untouched." /SD IDOK
  Abort
upgrade:
  IfFileExists "$INSTDIR\version.json" +4
  SetErrorLevel 18
  MessageBox MB_ICONSTOP "Incomplete previous installation. Check the folder for a .previous backup before continuing." /SD IDOK
  Abort
  ; Private builds with a different payload must be removed by their own uninstaller.
  IfFileExists "$INSTDIR\vcruntime140.dll" legacy
  IfFileExists "$INSTDIR\runtime\vcruntime140.dll" legacy
  IfFileExists "$INSTDIR\.previous\*.*" interrupted
  IfFileExists "$INSTDIR\.incoming\*.*" interrupted
  !insertmacro CheckWorker "runtime\SeedTiming.exe"
  !insertmacro CheckWorker "runtime\SeedTiming-M30.exe"
  !insertmacro CheckWorker "runtime\python\python.exe"
  !insertmacro CheckWorker "runtime\renode\renode.exe"
  ; A mapped executable can sometimes be renamed. Check exclusive write
  ; access first, without writing or truncating the running image.
  !insertmacro CheckWorker "SeedBench.exe"
  ClearErrors
  IfFileExists "$INSTDIR\SeedBench.check" 0 +4
  SetErrorLevel 16
  MessageBox MB_ICONSTOP "Move the existing SeedBench.check file to a safe location first." /SD IDOK
  Abort
  Rename "$INSTDIR\SeedBench.exe" "$INSTDIR\SeedBench.check"
  IfErrors locked
  Rename "$INSTDIR\SeedBench.check" "$INSTDIR\SeedBench.exe"
  IfErrors locked
begin:
  ClearErrors
  CreateDirectory "$INSTDIR"
  IfErrors inaccessible
  System::Call 'kernel32::GetDiskFreeSpaceExW(w "$INSTDIR", *l .r4, p 0, p 0) i.r5'
  StrCmp $5 0 inaccessible
  System::Int64Op $4 < @MINBYTES@
  Pop $4
  StrCmp $4 1 space unpack
space:
  SetErrorLevel 20
  MessageBox MB_ICONSTOP "Not enough space to stage SeedBench. Free at least @MINMIB@ MiB and retry." /SD IDOK
  Abort
inaccessible:
  MessageBox MB_ICONSTOP "Choose a writable installation folder and check its permissions." /SD IDOK
  SetErrorLevel 14
  Abort
unpack:
  ; Only a newly created, private staging directory may be cleared.
  System::Call 'kernel32::CreateDirectoryW(w "$INSTDIR\.incoming", p 0) i.r5'
  StrCmp $5 0 inaccessible
  ClearErrors
  SetOutPath "$INSTDIR\.incoming"
  IfErrors failed
  SetOverwrite off
  ClearErrors
  File /r "@PAYLOAD@\*.*"
  IfErrors failed
  DetailPrint "Checking runtime downloads and installation files..."
  ClearErrors
  ExecWait '"$PLUGINSDIR\Acquire.exe" "$INSTDIR\.incoming" "$EXEDIR\SeedBench-Dependencies" $Mode' $0
  IfErrors failed
  StrCmp $0 0 prepared
  SetOutPath "$TEMP"
  !insertmacro ClearOwned "$INSTDIR\.incoming"
  StrCmp $1 "" 0 +2
  RMDir "$INSTDIR"
  StrCmp $0 2 cancelled
  SetErrorLevel 11
  Abort "Setup stopped before activation. Check your connection and the dependency archives, then retry."
cancelled:
  SetErrorLevel 2
  Abort "Setup cancelled. Run Setup again when you are ready."
prepared:
  DetailPrint "Finalizing SeedBench..."
  WriteUninstaller "$INSTDIR\.incoming\Uninstall.exe"
  IfErrors failed
  SetOutPath "$INSTDIR"
  StrCmp $1 "" commit
  CreateDirectory "$INSTDIR\.previous"
  ClearErrors
@BACKUP@
  Goto commit
restore:
@RESTORE@
  RMDir "$INSTDIR\.previous"
  Goto failed
commit:
  ClearErrors
@COMMIT@
  Goto success
rollback:
@ROLLBACK@
  StrCmp $1 "" failed restore
success:
  ; Critical per-user registration must round trip while rollback is possible.
  ReadRegStr $R1 HKCU "${KEY}" "UninstallString"
  ReadRegStr $R2 HKCU "${KEY}" "RemovalPlan"
  ReadRegStr $R3 HKCU "${KEY}" "DisplayName"
  ClearErrors
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
  WriteRegStr HKCU "${KEY}" "DisplayName" "SeedBench"
  WriteRegStr HKCU "${KEY}" "RemovalPlan" "@PLAN@"
  IfErrors registrationFailed
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" 0 registrationFailed
  ReadRegStr $0 HKCU "${KEY}" "UninstallString"
  StrCmp $0 '$\"$INSTDIR\Uninstall.exe$\"' 0 registrationFailed
  ReadRegStr $0 HKCU "${KEY}" "DisplayName"
  StrCmp $0 "SeedBench" 0 registrationFailed
  ReadRegStr $0 HKCU "${KEY}" "RemovalPlan"
  StrCmp $0 "@PLAN@" registeredOK registrationFailed
registrationFailed:
  DetailPrint "Cannot register SeedBench for this Windows account. Restoring the previous state."
  !insertmacro RestoreValue InstallLocation $1
  !insertmacro RestoreValue UninstallString $R1
  !insertmacro RestoreValue RemovalPlan $R2
  !insertmacro RestoreValue DisplayName $R3
  DeleteRegKey /ifempty HKCU "${KEY}"
  ClearErrors
  Goto rollback
registeredOK:
  RMDir "$INSTDIR\.incoming"
  StrCmp $1 "" +2
  Call ClearBackup
  DetailPrint "Ready to launch"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "@VERSION@"
  ; The direct /S launcher does not wait. Do not advertise it as a
  ; synchronous uninstall command. Use the matching Setup /S /REMOVE.
  DeleteRegValue HKCU "${KEY}" "QuietUninstallString"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\SeedBench.exe"
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" @KIB@
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  !insertmacro MakeLink Menu "$SMPROGRAMS"
  ${GetParameters} $2
  ClearErrors
  ${GetOptions} $2 "/DESKTOP" $3
  IfErrors +2
  Call DesktopLink
  SetErrorLevel 0
  Goto done
failed:
  SetErrorLevel 21
  SetOutPath "$TEMP"
  !insertmacro ClearOwned "$INSTDIR\.incoming"
  MessageBox MB_ICONSTOP "Installation failed. Check disk space and folder permissions. Close SeedBench and try again." /SD IDOK
  Abort
legacy:
  SetErrorLevel 22
  MessageBox MB_ICONSTOP "Back up your projects, then uninstall the earlier build using Windows Settings before installing this version. Files were left untouched." /SD IDOK
  Abort
locked:
  SetErrorLevel 19
  MessageBox MB_ICONSTOP "Close SeedBench and retry installation." /SD IDOK
  Abort
interrupted:
  SetErrorLevel 18
  MessageBox MB_ICONSTOP "Setup found .incoming or .previous. Keep these folders safe and follow the recovery steps in First_steps.md before retrying." /SD IDOK
  Abort
done:
SectionEnd

Function PrepareHelper
  File /oname=$PLUGINSDIR\Acquire.exe "@HELPER@"
FunctionEnd

!macro RetireExact id rel size probe a b c d e f g h
  ClearErrors
  FileOpen $4 "$INSTDIR\.previous\${rel}" r
  IfErrors keep${id}
  System::Alloc ${probe}
  Pop $5
  StrCmp $5 0 Close${id}
  ; Read one extra byte to reject a longer file with the same prefix.
  System::Call 'kernel32::ReadFile(p r4, p r5, i ${probe}, *i .r6, p 0) i.r7'
  StrCmp $7 1 0 Bytes${id}
  StrCmp $6 ${size} 0 Bytes${id}
  System::Alloc 32
  Pop $8
  StrCmp $8 0 Bytes${id}
  System::Call 'crypt32::CryptHashCertificate2(w "SHA256", i 0, p 0, p r5, i ${size}, p r8, *i 32) i.r7'
  StrCmp $7 1 0 Digest${id}
  ; Compare all eight little-endian DWORDs of the expected SHA-256.
  System::Call '*$8(i .r0, i .r1, i .r2, i .r3, i .r6, i .r7, i .r9, i .R0)'
  IntCmp $0 ${a} 0 Digest${id} Digest${id}
  IntCmp $1 ${b} 0 Digest${id} Digest${id}
  IntCmp $2 ${c} 0 Digest${id} Digest${id}
  IntCmp $3 ${d} 0 Digest${id} Digest${id}
  IntCmp $6 ${e} 0 Digest${id} Digest${id}
  IntCmp $7 ${f} 0 Digest${id} Digest${id}
  IntCmp $9 ${g} 0 Digest${id} Digest${id}
  IntCmp $R0 ${h} 0 Digest${id} Digest${id}
  FileClose $4
  System::Free $8
  System::Free $5
  Delete "$INSTDIR\.previous\${rel}"
  Goto keep${id}
Digest${id}:
  System::Free $8
Bytes${id}:
  System::Free $5
Close${id}:
  FileClose $4
keep${id}:
!macroend

Function ClearBackup
  ; Only delete exact retired files. Leave changed content in .previous.
  !insertmacro RetireExact Packet "runtime\renode\PacketDotNet.dll" 188416 188417 0xdf290385 0xe7e5dd67 0xa290ecce 0x1dfa73b4 0x71246de7 0x7bd3f388 0xae66e52b 0xf8289974
  ReadRegStr $0 HKCU "${KEY}" "DisplayVersion"
  StrCmp $0 "0.20.1" checkNotice
  StrCmp $0 "0.23.1" checkNotice clearCurrent
checkNotice:
  !insertmacro RetireExact Font "licenses\JetBrainsMono.txt" 4399 4400 0x36c1f030 0x428ec8e3 0xac91072d 0x873872d9 0xa954900f 0x4cc39b72 0x4e0dfff2 0xadc4cad8
clearCurrent:
  ClearErrors
  !insertmacro ClearOwned "$INSTDIR\.previous"
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" registered
  MessageBox MB_ICONSTOP "This directory does not match the registered installation." /SD IDOK
  SetErrorLevel 12
  Abort
registered:
  ReadRegStr $0 HKCU "${KEY}" "RemovalPlan"
  StrCmp $0 "@PLAN@" 0 wrongPlan
  !insertmacro CheckWorker "runtime\SeedTiming.exe"
  !insertmacro CheckWorker "runtime\SeedTiming-M30.exe"
  !insertmacro CheckWorker "runtime\python\python.exe"
  !insertmacro CheckWorker "runtime\renode\renode.exe"
  !insertmacro CheckWorker "SeedBench.exe"
  ; Keep the removal entry until all owned files have gone. A lock
  ; during deletion leaves a retryable, registered partial install.
  SetOutPath "$TEMP"
@REMOVE@
  !insertmacro RemoveLink Menu "$SMPROGRAMS"
  !insertmacro RemoveLink Desktop "$DESKTOP"
  Delete "$INSTDIR\Uninstall.exe"
  IfFileExists "$INSTDIR\Uninstall.exe" removalFailed
  RMDir "$INSTDIR"
  ClearErrors
  DeleteRegKey HKCU "${KEY}"
  IfErrors removalFailed
  SetErrorLevel 0
  Goto removed
wrongPlan:
  MessageBox MB_ICONSTOP "Use the uninstaller belonging to the current SeedBench installation." /SD IDOK
  SetErrorLevel 12
  Abort
removalFailed:
  MessageBox MB_ICONSTOP "Removal incomplete. Close programs using these files, check permissions and run the matching Setup with /S /REMOVE again." /SD IDOK
  SetErrorLevel 13
  Abort
removed:
SectionEnd
