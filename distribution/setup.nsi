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
!define MUI_DIRECTORYPAGE_TEXT_TOP "Install this independent community project for this Windows account. Choose an empty folder or your existing installation. No administrator rights or additional downloads are required."
!define MUI_FINISHPAGE_RUN "$INSTDIR\SeedBench.exe"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopLink
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  SetShellVarContext current
  ${If} ${RunningX64}
  ${Else}
    MessageBox MB_ICONSTOP "This package requires Windows x64." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd
Function DesktopLink
  CreateShortCut "$DESKTOP\SeedBench.lnk" "$INSTDIR\SeedBench.exe"
  WriteRegDWORD HKCU "${KEY}" "Desktop" 1
FunctionEnd

!macro ClearOwned folder
@DELETE@
  RMDir "${folder}"
!macroend

!macro CheckWorker path
  IfFileExists "$INSTDIR\${path}" 0 +6
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\${path}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r4'
  StrCmp $4 -1 0 +3
  MessageBox MB_ICONSTOP "Close SeedBench and its analysis workers before continuing." /SD IDOK
  Abort
  System::Call 'kernel32::CloseHandle(p r4)'
!macroend

Section "SeedBench"
  ReadRegStr $1 HKCU "${KEY}" "InstallLocation"
  StrCmp $1 "$INSTDIR" upgrade checkfresh
checkfresh:
  StrCmp $1 "" +3
  MessageBox MB_ICONSTOP "Uninstall the previous copy before changing its location." /SD IDOK
  Abort
  IfFileExists "$INSTDIR\*.*" 0 begin
  MessageBox MB_ICONSTOP "Choose a new empty folder. Existing files were left untouched." /SD IDOK
  Abort
upgrade:
  IfFileExists "$INSTDIR\version.json" +3
  MessageBox MB_ICONSTOP "Incomplete previous installation. Check the folder for a .previous backup before continuing." /SD IDOK
  Abort
  IfFileExists "$INSTDIR\.previous\*.*" interrupted
  IfFileExists "$INSTDIR\.incoming\*.*" interrupted
  !insertmacro CheckWorker "runtime\SeedTiming.exe"
  !insertmacro CheckWorker "runtime\python\python.exe"
  !insertmacro CheckWorker "runtime\renode\renode.exe"
  ; A mapped executable can sometimes be renamed. Check exclusive write
  ; access first, without writing or truncating the running image.
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\SeedBench.exe", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r4'
  StrCmp $4 -1 0 +3
  MessageBox MB_ICONSTOP "Close SeedBench and check permissions before continuing." /SD IDOK
  Abort
  System::Call 'kernel32::CloseHandle(p r4)'
  ClearErrors
  Rename "$INSTDIR\SeedBench.exe" "$INSTDIR\SeedBench.check"
  IfErrors locked
  Rename "$INSTDIR\SeedBench.check" "$INSTDIR\SeedBench.exe"
  IfErrors locked
begin:
  CreateDirectory "$INSTDIR"
  System::Call 'kernel32::GetDiskFreeSpaceExW(w "$INSTDIR", *l .r4, p 0, p 0) i.r5'
  StrCmp $5 0 unpack
  System::Int64Op $4 < @MINBYTES@
  Pop $4
  StrCmp $4 1 space unpack
space:
  MessageBox MB_ICONSTOP "Not enough space to stage SeedBench. Free at least @MINMIB@ MiB and retry." /SD IDOK
  Abort
unpack:
  SetOutPath "$INSTDIR\.incoming"
  SetOverwrite off
  ClearErrors
  File /r "@PAYLOAD@\*.*"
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
  RMDir "$INSTDIR\.incoming"
  StrCmp $1 "" +2
  Call ClearBackup
  WriteRegStr HKCU "${KEY}" "DisplayName" "SeedBench"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "@VERSION@"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '$\"$INSTDIR\Uninstall.exe$\" /S'
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\SeedBench.exe"
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" @KIB@
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  CreateShortCut "$SMPROGRAMS\SeedBench.lnk" "$INSTDIR\SeedBench.exe"
  ${GetParameters} $2
  ClearErrors
  ${GetOptions} $2 "/DESKTOP" $3
  IfErrors +2
  Call DesktopLink
  Goto done
failed:
  !insertmacro ClearOwned "$INSTDIR\.incoming"
  MessageBox MB_ICONSTOP "Installation failed. Check disk space and folder permissions. Close SeedBench and try again." /SD IDOK
  Abort
locked:
  MessageBox MB_ICONSTOP "Close SeedBench and retry installation." /SD IDOK
  Abort
interrupted:
  MessageBox MB_ICONSTOP "Installation was interrupted. Preserve .previous and follow the recovery instructions in First_steps.md." /SD IDOK
  Abort
done:
SectionEnd

Function ClearBackup
  ; Only these older packages shipped this obsolete notice. Remove the
  ; original bytes after commit. Keep changed and unrelated files intact.
  ReadRegStr $0 HKCU "${KEY}" "DisplayVersion"
  StrCmp $0 "0.20.1" checkNotice
  StrCmp $0 "0.23.1" checkNotice clearCurrent
checkNotice:
  ClearErrors
  FileOpen $4 "$INSTDIR\.previous\licenses\JetBrainsMono.txt" r
  IfErrors clearCurrent
  System::Alloc 4400
  Pop $5
  StrCmp $5 0 closeNotice
  ; Read one extra byte to reject a longer file with the same prefix.
  System::Call 'kernel32::ReadFile(p r4, p r5, i 4400, *i .r6, p 0) i.r7'
  StrCmp $7 1 0 freeNotice
  StrCmp $6 4399 0 freeNotice
  System::Alloc 32
  Pop $8
  StrCmp $8 0 freeNotice
  System::Call 'crypt32::CryptHashCertificate2(w "SHA256", i 0, p 0, p r5, i 4399, p r8, *i 32) i.r7'
  StrCmp $7 1 0 freeDigest
  ; Little-endian DWORDs of SHA256 30f0c136e3c88e422d0791acd97238870f9054a9729bc34cf2ff0d4ed8cac4ad
  System::Call '*$8(i .r0, i .r1, i .r2, i .r3, i .r6, i .r7, i .r9, i .R0)'
  IntCmp $0 0x36c1f030 0 freeDigest freeDigest
  IntCmp $1 0x428ec8e3 0 freeDigest freeDigest
  IntCmp $2 0xac91072d 0 freeDigest freeDigest
  IntCmp $3 0x873872d9 0 freeDigest freeDigest
  IntCmp $6 0xa954900f 0 freeDigest freeDigest
  IntCmp $7 0x4cc39b72 0 freeDigest freeDigest
  IntCmp $9 0x4e0dfff2 0 freeDigest freeDigest
  IntCmp $R0 0xadc4cad8 0 freeDigest freeDigest
  FileClose $4
  System::Free $8
  System::Free $5
  Delete "$INSTDIR\.previous\licenses\JetBrainsMono.txt"
  Goto clearCurrent
freeDigest:
  System::Free $8
freeNotice:
  System::Free $5
closeNotice:
  FileClose $4
clearCurrent:
  ClearErrors
  !insertmacro ClearOwned "$INSTDIR\.previous"
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" +3
  MessageBox MB_ICONSTOP "This directory does not match the registered installation." /SD IDOK
  Abort
  !insertmacro CheckWorker "runtime\SeedTiming.exe"
  !insertmacro CheckWorker "runtime\python\python.exe"
  !insertmacro CheckWorker "runtime\renode\renode.exe"
  ; A mapped executable can sometimes be renamed. Check exclusive write
  ; access first, without writing or truncating the running image.
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\SeedBench.exe", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r4'
  StrCmp $4 -1 0 +3
  MessageBox MB_ICONSTOP "Close SeedBench and check permissions before continuing." /SD IDOK
  Abort
  System::Call 'kernel32::CloseHandle(p r4)'
  ClearErrors
  Rename "$INSTDIR\SeedBench.exe" "$INSTDIR\SeedBench.check"
  IfErrors 0 +3
  MessageBox MB_ICONSTOP "Close SeedBench and retry removal." /SD IDOK
  Abort
  Delete "$INSTDIR\SeedBench.check"
  Delete "$SMPROGRAMS\SeedBench.lnk"
  ReadRegDWORD $0 HKCU "${KEY}" "Desktop"
  StrCmp $0 1 0 +2
  Delete "$DESKTOP\SeedBench.lnk"
  !insertmacro ClearOwned "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
