# Windows release through the Microsoft Store (plan DIST-1)

Microsoft re-signs Store packages, so users see no SmartScreen warning. This has to be done on a Windows machine.

## One-time setup
1. Register an individual developer account in Microsoft Partner Center (storedeveloper.microsoft.com).
2. Reserve the app name "Astrodai Companion". Partner Center then shows the **Package/Identity/Name**, **Publisher** (CN=…) and **Store ID**. Put the Store ID into `astro-website/src/data/companion.ts` (`STORE_ID`).

## Each release
1. On Windows, with Rust and Node installed: `cd app && npm ci && cargo tauri build --bundles nsis` (gives the built `astrodai-companion.exe` under `target/release/`).
2. Make the MSIX from the release folder with Microsoft's `makeappx` (Windows SDK) or the MSIX Packaging Tool, using `AppxManifest.xml` below with the Partner Center identity values.
3. Upload the `.msix` in Partner Center → Packages, fill in the listing, submit for certification.

## AppxManifest.xml essentials
```xml
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities">
  <Identity Name="(from Partner Center)" Publisher="CN=(from Partner Center)" Version="0.1.0.0" ProcessorArchitecture="x64" />
  <Properties><DisplayName>Astrodai Companion</DisplayName><PublisherDisplayName>Astrodai</PublisherDisplayName><Logo>icons\StoreLogo.png</Logo></Properties>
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
- Clean Windows 11 VM: `winget install --id <Store ID> -s msstore` run by Claude Code and by Codex installs and opens the app.
- The app finds `claude` / `codex` installed via npm (`%APPDATA%\npm`) and via the native installer (`%USERPROFILE%\.local\bin`) when started from the Start menu.
- Certification passes with `runFullTrust` and the submission note: "The app starts the user's own Claude Code or Codex command-line tool to answer questions about their chart file."
