; The installer's part in the SH-201's WinUSB setup (Task 26), as
; docs/design/winusb-setup.md describes it. The editor is installed per
; machine, so the installer and the uninstaller run as administrator and
; the helper needs no UAC prompt of its own here.
;
; - After installing, the installer offers the setup when an SH-201 without
;   a driver is plugged in: `sh201-usb-setup.exe --check` exits with 7 then.
; - Before uninstalling, the uninstaller offers the undo. A reinstall runs
;   the old uninstaller too, so the question names that case.
; - Yes is the default in both (the owner's choice of 2026-12-16). Silent,
;   passive (/P) and update (/UPDATE) runs never set up or undo anything.
;
; Tauri includes this file before it declares $PassiveMode and $UpdateMode;
; the macros only expand inside its sections, after those declarations.

!include LogicLib.nsh

!define SH201_USB_SETUP "$INSTDIR\sh201-usb-setup.exe"

; Sets $R9 to 1 if this run may ask the user, else to 0.
!macro SH201_MAY_ASK
  StrCpy $R9 1
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    StrCpy $R9 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Push $0
  Push $R9
  !insertmacro SH201_MAY_ASK
  ${If} $R9 = 1
  ${AndIf} ${FileExists} "${SH201_USB_SETUP}"
    ; nsExec gives the exit code, or "error" if the helper did not start, so
    ; the codes are compared as text: "error" must not count as 0.
    nsExec::Exec '"${SH201_USB_SETUP}" --check'
    Pop $0
    ${If} $0 == "7"
      ${If} ${Cmd} `MessageBox MB_YESNO|MB_ICONQUESTION "An SH-201 is connected, and Windows has no driver for it.$\r$\n$\r$\nSet up USB access now? Windows then uses its own USB driver for the SH-201 (WinUSB, part of Windows). Secure Boot and your other security settings stay on. You can undo this in the editor's Settings, or when you uninstall the editor." IDYES`
        DetailPrint "Setting up USB access for the SH-201..."
        nsExec::ExecToLog '"${SH201_USB_SETUP}"'
        Pop $0
        ${If} $0 == "0"
          MessageBox MB_OK|MB_ICONINFORMATION "USB access for the SH-201 is set up."
        ${ElseIf} $0 == "2"
          MessageBox MB_OK|MB_ICONINFORMATION "USB access for the SH-201 is set up. Windows needs a restart to finish."
        ${Else}
          MessageBox MB_OK|MB_ICONEXCLAMATION "The USB setup did not succeed (code $0). The editor offers it again when the SH-201 is connected."
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
  Pop $R9
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Push $0
  Push $R9
  !insertmacro SH201_MAY_ASK
  ${If} $R9 = 1
  ${AndIf} ${FileExists} "${SH201_USB_SETUP}"
    ${If} ${Cmd} `MessageBox MB_YESNO|MB_ICONQUESTION "Also remove the USB setup for the SH-201?$\r$\n$\r$\nWindows then has no driver for the SH-201 again, as before the editor was installed. Choose No if you are installing the editor again." IDYES`
      DetailPrint "Removing the USB setup for the SH-201..."
      nsExec::ExecToLog '"${SH201_USB_SETUP}" --undo'
      Pop $0
      ${If} $0 == "2"
        MessageBox MB_OK|MB_ICONINFORMATION "The USB setup is removed. Windows needs a restart to finish."
      ${ElseIf} $0 != "0"
        MessageBox MB_OK|MB_ICONEXCLAMATION "The USB setup could not be removed (code $0). In Device Manager, show hidden devices and uninstall each SH-201 under Universal Serial Bus devices."
      ${EndIf}
    ${EndIf}
  ${EndIf}
  Pop $R9
  Pop $0
!macroend
