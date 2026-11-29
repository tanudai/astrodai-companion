Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

function Test-ObsidianInstalled {
    $roots = @(
        [Environment]::GetEnvironmentVariable('LOCALAPPDATA'),
        [Environment]::GetEnvironmentVariable('ProgramFiles'),
        [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    )
    $candidates = @()
    if ($roots[0]) {
        $candidates += (Join-Path $roots[0] 'Programs\Obsidian\Obsidian.exe')
        $candidates += (Join-Path $roots[0] 'Obsidian\Obsidian.exe')
    }
    if ($roots[1]) { $candidates += (Join-Path $roots[1] 'Obsidian\Obsidian.exe') }
    if ($roots[2]) { $candidates += (Join-Path $roots[2] 'Obsidian\Obsidian.exe') }
    if ($env:USERPROFILE) { $candidates += (Join-Path $env:USERPROFILE 'scoop\apps\obsidian\current\Obsidian.exe') }
    foreach ($p in $candidates) {
        if (Test-Path -LiteralPath $p -PathType Leaf) { return $true }
    }
    return $false
}

if (Test-ObsidianInstalled) {
    Write-Output 'Obsidian is already installed.'
    exit 0
}

$tmpExe = Join-Path $env:TEMP 'astrodai-obsidian-setup.exe'
Remove-Item -LiteralPath $tmpExe -Force -ErrorAction SilentlyContinue

try {
    Write-Output 'Finding the latest official Obsidian release...'
    $headers = @{ 'User-Agent' = 'Astrodai-Companion-Setup' }
    $release = Invoke-RestMethod -Uri 'https://api.github.com/repos/obsidianmd/obsidian-releases/releases/latest' -Headers $headers -TimeoutSec 30
    $asset = $release.assets | Where-Object { $_.name -match '^Obsidian-.*\.exe$' -and $_.name -notmatch 'arm64' } | Select-Object -First 1
    if (-not $asset -or -not ($asset.browser_download_url -like 'https://github.com/obsidianmd/obsidian-releases/releases/download/*')) {
        throw 'Could not locate the official Obsidian Windows installer on GitHub.'
    }

    $url = [string]$asset.browser_download_url
    Write-Output "Downloading $($asset.name)..."
    Invoke-WebRequest -Uri $url -OutFile $tmpExe -UseBasicParsing -TimeoutSec 300

    Write-Output "Verifying Obsidian's publisher signature..."
    $sig = Get-AuthenticodeSignature -LiteralPath $tmpExe
    if ($sig.Status -ne 'Valid' -or -not ($sig.SignerCertificate.Subject -match 'Dynalist Inc|Obsidian')) {
        throw "Signature verification failed ($($sig.Status): $($sig.SignerCertificate.Subject))."
    }

    Write-Output 'Installing Obsidian...'
    $proc = Start-Process -FilePath $tmpExe -ArgumentList '/S' -Wait -PassThru
    if ($proc.ExitCode -ne 0) {
        throw "Obsidian installer exited with code $($proc.ExitCode)."
    }

    if (-not (Test-ObsidianInstalled)) {
        throw 'Obsidian installer finished, but Obsidian.exe was not found.'
    }
    Write-Output 'Obsidian installed.'
}
catch {
    Write-Output "GitHub installer fallback check: $($_.Exception.Message)"
    $winget = Get-Command winget -ErrorAction SilentlyContinue
    if ($winget) {
        Write-Output 'Trying winget install Obsidian.Obsidian...'
        & $winget.Source install -e --id Obsidian.Obsidian --silent --accept-source-agreements --accept-package-agreements
        if ($LASTEXITCODE -eq 0 -and (Test-ObsidianInstalled)) {
            Write-Output 'Obsidian installed via winget.'
            exit 0
        }
    }
    Write-Output 'Could not install Obsidian automatically.'
    exit 1
}
finally {
    Remove-Item -LiteralPath $tmpExe -Force -ErrorAction SilentlyContinue
}
