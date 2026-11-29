# Windows release through the Microsoft Store (plan DIST-1)

Microsoft re-signs Store packages, so users see no SmartScreen warning. This has to be done on a Windows machine.

## Partner Center identity (Astrodai)
- **App Name:** `astrodai`
- **Package/Identity/Name:** `TanuSharma.Astrodai`
- **Package/Identity/Publisher:** `CN=AA79164F-2B64-457E-8EE4-A684E157D424`
- **PublisherDisplayName:** `Tanu Sharma`
- **Store ID:** `9NNDFRHC7843` (`STORE_ID` in `astro-website/src/data/companion.ts`)
- **Microsoft Store URL (live after certification):** `https://apps.microsoft.com/detail/9NNDFRHC7843`
- **Windows Store deep link:** `ms-windows-store://pdp/?productid=9NNDFRHC7843`
- **winget command (live after certification):** `winget install --id 9NNDFRHC7843 -s msstore`

## Direct Windows installer (GitHub Release, unsigned)
- **Download URL:** `https://github.com/tanudai/astrodai-companion/releases/download/v0.1.0/Astrodai-Companion-0.1.0-windows-x64-setup.exe`
- Built from `app/src-tauri/nsis/hooks.nsh` + `install-obsidian.ps1`: installs Astrodai Companion and automatically downloads, signature-verifies (`Dynalist Inc`), and installs Obsidian if not already on the PC.
- Shows a bypassable SmartScreen warning ("More info → Run anyway") because it is unsigned.

## Each release
1. On Windows, with Rust, Node, and the Windows 10/11 SDK (`makeappx.exe`) installed:
   - Build release binary + NSIS wizard: `cd app && npm ci && npx @tauri-apps/cli@2 build --bundles nsis`
   - Package MSIX for Microsoft Store:
     ```powershell
     powershell -NoProfile -ExecutionPolicy Bypass -File .\release\make-msix.ps1 `
       -Name "TanuSharma.Astrodai" `
       -Publisher "CN=AA79164F-2B64-457E-8EE4-A684E157D424" `
       -PublisherDisplayName "Tanu Sharma" `
       -DisplayName "astrodai" `
       -Version "0.1.0.0"
     ```
2. Upload `release\out\Astrodai-Companion-0.1.0.0-x64.msix` in Partner Center → Packages, fill in the listing, submit for certification.

## AppxManifest.xml essentials
```xml
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities">
  <Identity Name="TanuSharma.Astrodai" Publisher="CN=AA79164F-2B64-457E-8EE4-A684E157D424" Version="0.1.0.0" ProcessorArchitecture="x64" />
  <Properties><DisplayName>astrodai</DisplayName><PublisherDisplayName>Tanu Sharma</PublisherDisplayName><Logo>icons\StoreLogo.png</Logo></Properties>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" /></Dependencies>
  <Resources><Resource Language="en-us" /><Resource Language="hi-in" /></Resources>
  <Applications>
    <Application Id="AstrodaiCompanion" Executable="astrodai-companion.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="Astrodai Companion" Description="Ask your chart with your own Claude Code or Codex"
        BackgroundColor="#183d35" Square150x150Logo="icons\Square150x150Logo.png" Square44x44Logo="icons\Square44x44Logo.png" />
    </Application>
  </Applications>
  <!-- runFullTrust lets the app start claude.exe / codex.exe; declare why in the Store submission notes. -->
  <Capabilities><rescap:Capability Name="runFullTrust" /><Capability Name="internetClient" /></Capabilities>
</Package>
```

## Things the Store build must do differently
- **No self-updater.** Store apps update through the Store; leave `tauri-plugin-updater` out of the Store build.
- **Workspace in Documents.** MSIX virtualises AppData, so the app keeps everything in `%USERPROFILE%\Documents\Astrodai` (already the case).
- **WebView2** is part of Windows 10/11; nothing to bundle.

## Before calling it done
- Clean Windows 11 VM: `winget install --id 9NNDFRHC7843 -s msstore` run by Claude Code and by Codex installs and opens the app.
- The app finds `claude` / `codex` installed via npm (`%APPDATA%\npm`), via the native/Desktop installers (`%USERPROFILE%\.local\bin`, `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin`), when started from the Start menu.
- Certification passes with `runFullTrust` and the submission note: "Win32/Rust desktop app (Tauri/WebView2) using runFullTrust to: (1) launch the user's own locally installed Claude Code (claude.exe) or Codex (codex.exe) CLI in read-only mode to answer chart questions, (2) run their local status checks/login/installers and open Obsidian, and (3) store chart workspaces and Markdown readings in Documents\Astrodai. No background services or elevation."
