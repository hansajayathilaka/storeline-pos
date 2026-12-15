; Storeline NSIS installer hooks (SEC-010).
;
; Tauri includes this file through bundle.windows.nsis.installerHooks in
; src-tauri/tauri.conf.json. The macro names are the ones the Tauri 2 bundler accepts
; (NSIS_HOOK_PREINSTALL, NSIS_HOOK_POSTINSTALL, NSIS_HOOK_PREUNINSTALL,
; NSIS_HOOK_POSTUNINSTALL, NSIS_HOOK_PREFINISHPAGE).
;
; SEC-010: the shop data folder, %ProgramData%\Storeline, is shared by every Windows
; user of the PC. A file one user creates must be writable by the others, so the
; built-in Users group (SID S-1-5-32-545, the same in every language) gets Modify on
; the folder, inherited by new files and sub-folders. The installer runs elevated
; (installMode perMachine), so it may change the folder's ACL.
;
; Compile-checked with makensis 3.10 (warnings as errors). The ACL result is not
; verified: it needs a Windows install (docs/04-plan/dev-environment.md §6).

!macro NSIS_HOOK_POSTINSTALL
  ; The all-users data folder comes from the ProgramData environment variable, the same
  ; rule sl-host's default_data_dir uses. This avoids relying on an NSIS path constant
  ; that the Tauri template does not use.
  ReadEnvStr $0 "ProgramData"
  StrCmp $0 "" 0 +2
  StrCpy $0 "C:\ProgramData"
  StrCpy $1 "$0\Storeline"

  CreateDirectory "$1"

  ; (OI)(CI)M: Modify, inherited by files (OI) and folders (CI). $\" is a literal quote,
  ; so a path with spaces stays one argument.
  StrCpy $2 "icacls $\"$1$\" /grant *S-1-5-32-545:(OI)(CI)M"
  nsExec::ExecToStack $2
  Pop $3 ; exit code of icacls (on top of the stack)
  Pop $4 ; console output

  ; Exit code 0 jumps over the failure block below (3 lines, so +4 lands after Abort).
  StrCmp $3 "0" +4 0
  DetailPrint "Could not give the Users group access to $1 (icacls exit $3): $4"
  MessageBox MB_OK|MB_ICONSTOP "Storeline could not set the shared data folder permissions on $1. Storeline users on this PC could not save data. Run the installer again as an administrator."
  Abort
!macroend
