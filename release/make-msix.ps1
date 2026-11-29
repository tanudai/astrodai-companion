<#
.SYNOPSIS
Packages target\release\astrodai-companion.exe into an unsigned .msix for Microsoft Store upload.
Microsoft Partner Center re-signs the .msix during Store certification (no local code-signing cert needed).

.EXAMPLE
.\release\make-msix.ps1 -Name "12345TanuSharma.AstrodaiCompanion" -Publisher "CN=XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX" -PublisherDisplayName "Tanu Sharma"
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Name,

    [Parameter(Mandatory = $true)]
    [string]$Publisher,

    [string]$PublisherDisplayName = "Astrodai",
    [string]$DisplayName = "Astrodai Companion",
    [string]$Version = "0.1.0.0"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Exe = Join-Path $Root "target\release\astrodai-companion.exe"
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    throw "Release binary not found at $Exe. Build first: cd app && npm run build && cargo build --release -p astrodai-companion"
}

$MakeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName
if (-not $MakeAppx) {
    throw "makeappx.exe not found under C:\Program Files (x86)\Windows Kits\10\bin. Install the Windows 10/11 SDK."
}

Add-Type -AssemblyName System.Web
$esc = { param([string]$s) [System.Security.SecurityElement]::Escape($s) }

$Stage = Join-Path $Root "release\out\msix-staging"
$OutDir = Join-Path $Root "release\out"
$OutMsix = Join-Path $OutDir "Astrodai-Companion-$Version-x64.msix"

Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path (Join-Path $Stage "icons") | Out-Null
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-Item -LiteralPath $Exe -Destination (Join-Path $Stage "astrodai-companion.exe")
$IconSrc = Join-Path $Root "app\src-tauri\icons"
foreach ($f in @("StoreLogo.png", "Square44x44Logo.png", "Square71x71Logo.png", "Square150x150Logo.png", "Square310x310Logo.png", "Square89x89Logo.png", "Square107x107Logo.png", "Square142x142Logo.png", "Square284x284Logo.png")) {
    $p = Join-Path $IconSrc $f
    if (Test-Path -LiteralPath $p -PathType Leaf) {
        Copy-Item -LiteralPath $p -Destination (Join-Path $Stage "icons\$f")
    }
}

$Manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities">
  <Identity Name="$(& $esc $Name)" Publisher="$(& $esc $Publisher)" Version="$(& $esc $Version)" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>$(& $esc $DisplayName)</DisplayName>
    <PublisherDisplayName>$(& $esc $PublisherDisplayName)</PublisherDisplayName>
    <Logo>icons\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="en-us" />
    <Resource Language="hi-in" />
  </Resources>
  <Applications>
    <Application Id="AstrodaiCompanion" Executable="astrodai-companion.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements
        DisplayName="Astrodai Companion"
        Description="Ask your chart with your own Claude Code or Codex"
        BackgroundColor="#183d35"
        Square150x150Logo="icons\Square150x150Logo.png"
        Square44x44Logo="icons\Square44x44Logo.png" />
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <Capability Name="internetClient" />
  </Capabilities>
</Package>
"@

[System.IO.File]::WriteAllText((Join-Path $Stage "AppxManifest.xml"), $Manifest, [System.Text.UTF8Encoding]::new($false))

if (Test-Path -LiteralPath $OutMsix) {
    Remove-Item -LiteralPath $OutMsix -Force
}
& $MakeAppx pack /d $Stage /p $OutMsix /o
if ($LASTEXITCODE -ne 0) {
    throw "makeappx failed with exit code $LASTEXITCODE"
}

Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue
Write-Output "Created MSIX: $OutMsix"
