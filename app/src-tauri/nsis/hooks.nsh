; Custom NSIS hooks for Astrodai Companion (unsigned standalone Windows wizard).
; Pulls and installs Obsidian automatically if it isn't already on this PC.

!define MUI_WELCOMEPAGE_TEXT "Setup will guide you through the installation of Astrodai Companion.$\r$\n$\r$\nIf Obsidian is not already installed on this computer, Setup will also download the official Obsidian app and install it together with Astrodai Companion.$\r$\n$\r$\nClick Next to continue."

!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode <> 1
    ${If} ${FileExists} "$LOCALAPPDATA\Programs\Obsidian\Obsidian.exe"
    ${OrIf} ${FileExists} "$LOCALAPPDATA\Obsidian\Obsidian.exe"
    ${OrIf} ${FileExists} "$PROGRAMFILES64\Obsidian\Obsidian.exe"
    ${OrIf} ${FileExists} "$PROGRAMFILES32\Obsidian\Obsidian.exe"
      DetailPrint "Obsidian is already installed."
    ${Else}
      DetailPrint "Obsidian not found. Downloading and installing Obsidian..."
      File "/oname=$TEMP\astrodai-install-obsidian.ps1" "${TAURIDIR}\nsis\install-obsidian.ps1"
      nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$TEMP\astrodai-install-obsidian.ps1"'
      Pop $0
      Delete "$TEMP\astrodai-install-obsidian.ps1"
      ${If} $0 <> 0
        DetailPrint "Could not install Obsidian automatically (code $0). You can install it from inside Astrodai Companion."
        ${IfNot} ${Silent}
        ${AndIf} $PassiveMode <> 1
          MessageBox MB_ICONINFORMATION|MB_OK "Astrodai Companion was installed, but Obsidian could not be downloaded automatically.$\r$\n$\r$\nWhen you open Astrodai Companion, click Install next to Obsidian (or download it from https://obsidian.md/download)."
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
