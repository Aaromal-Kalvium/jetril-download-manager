function Get-PreviewVersion($releases, [int]$current) {
    $next = 0
    foreach ($release in $releases) {
        if ($release.draft -or $release.tag_name -cnotmatch '^preview-([1-9][0-9]{0,7})$') { continue }
        $n = [int]$Matches[1]
        if ($n -le $current -or $n -le $next) { continue }
        $manifest = @($release.assets | Where-Object { $_.name -ceq 'release.txt' -and $_.size -gt 0 -and $_.size -le 2048 })
        $exe = @($release.assets | Where-Object { $_.name -ceq 'Jetril.exe' -and $_.size -gt 0 -and $_.size -le 256MB })
        if ($manifest.Count -eq 1 -and $exe.Count -eq 1) { $next = $n }
    }
    return $next
}

function Read-PreviewManifest($manifest, $publicKey) {
    $ErrorActionPreference = 'Stop'
    if ((Get-Item -LiteralPath $manifest).Length -gt 2048) { throw 'Invalid release file' }
    $lines = [IO.File]::ReadAllLines($manifest)
    if ($lines.Count -ne 2 -or $lines[0] -cnotmatch '^Jetril-Windows-x64 ([1-9][0-9]{0,7}) ([A-F0-9]{64})$') { throw 'Invalid release file' }
    $version = [int]$Matches[1]
    $hash = $Matches[2]
    $rsa = [Security.Cryptography.RSA]::Create()
    try {
        $rsa.FromXmlString($publicKey)
        if (!$rsa.VerifyData([Text.Encoding]::ASCII.GetBytes($lines[0]),[Convert]::FromBase64String($lines[1]),[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)) { throw 'Release signature rejected' }
    } finally { $rsa.Dispose() }
    return @{ Version=$version; Hash=$hash }
}

function Check-Preview($target, [int]$current, $publicKey, [int]$appPid, [bool]$automatic) {
    $ErrorActionPreference = 'Stop'
    $local = Join-Path (Split-Path -Parent $target) 'updates\release.txt'
    if (Test-Path -LiteralPath $local) {
        $signed = Read-PreviewManifest $local $publicKey
        if ($signed.Version -gt $current) { return Install-Preview $target $current $publicKey $appPid }
    }
    $repo = 'Aaromal-Kalvium/jetril-download-manager'
    $releases = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases?per_page=30" -TimeoutSec 20 -UserAgent 'Jetril-Updates'
    $version = Get-PreviewVersion $releases $current
    if (!$version) {
        if (!$automatic) { return 'No newer signed Windows preview found on GitHub.' }
        return
    }
    $dir = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
    $manifest = Join-Path $dir 'release.txt'
    $file = Join-Path $dir 'Jetril.exe'
    [IO.Directory]::CreateDirectory($dir) | Out-Null
    try {
        $url = "https://github.com/$repo/releases/download/preview-$version"
        $ProgressPreference='SilentlyContinue'
        Invoke-WebRequest "$url/release.txt" -OutFile $manifest -UseBasicParsing -TimeoutSec 20
        $signed = Read-PreviewManifest $manifest $publicKey
        if ($signed.Version -ne $version) { throw 'Preview version mismatch' }
        if ([Windows.Forms.MessageBox]::Show("Download signed Preview $version from GitHub?",'Jetril updates','YesNo') -ne 'Yes') { return }
        Invoke-WebRequest "$url/Jetril.exe" -OutFile $file -UseBasicParsing -TimeoutSec 600
        return Install-Preview $target $current $publicKey $appPid $dir
    } finally {
        foreach ($path in $file,$manifest) { if ([IO.File]::Exists($path)) { [IO.File]::Delete($path) } }
        [IO.Directory]::Delete($dir)
    }
}

function Install-Preview($target, [int]$current, $publicKey, [int]$appPid, $feed=$null) {
    $ErrorActionPreference = 'Stop'
    $dir = Split-Path -Parent $target
    if (!$feed) { $feed = Join-Path $dir 'updates' }
    $manifest = Join-Path $feed 'release.txt'
    if (!(Test-Path -LiteralPath $manifest)) { return 'No local release found. Put the signed Jetril package in the updates folder beside the app.' }
    $signed = Read-PreviewManifest $manifest $publicKey
    $version = $signed.Version
    $hash = $signed.Hash
    if ($version -le $current) { return "No newer local preview. Installed preview $current." }
    $original = (Get-FileHash -LiteralPath $target).Hash
    $id = [guid]::NewGuid().ToString()
    $stage = Join-Path $dir "$id.tmp"
    $backup = Join-Path $dir "backup\Preview-$current-$id.exe"
    try {
        [IO.File]::Copy((Join-Path $feed 'Jetril.exe'), $stage)
        if ((Get-FileHash -LiteralPath $stage).Hash -ne $hash) { throw 'Package hash rejected' }
        if ($appPid) {
            $app = Get-Process -Id $appPid -ErrorAction Stop
            $choice = [Windows.Forms.MessageBox]::Show("Install verified Preview $version? If you choose Yes, finish or pause downloads and exit Jetril from the tray within 10 minutes.",'Jetril updates','YesNo')
            if ($choice -ne 'Yes') { return }
            if (!$app.WaitForExit(600000)) { throw 'Jetril is still running. Update cancelled.' }
        }
        [IO.Directory]::CreateDirectory((Split-Path -Parent $backup)) | Out-Null
        if ((Get-FileHash -LiteralPath $target).Hash -ne $original -or (Get-FileHash -LiteralPath $stage).Hash -ne $hash) { throw 'Files changed during update' }
        [IO.File]::Replace($stage,$target,$backup)
        try {
            if ((Get-FileHash -LiteralPath $target).Hash -ne $hash) { throw 'Installed file verification failed' }
        } catch {
            [IO.File]::Replace($backup,$target,$stage)
            throw
        }
        return "Preview $version installed. Reopen Jetril. Previous executable saved in backup."
    } finally {
        if ([IO.File]::Exists($stage)) { [IO.File]::Delete($stage) }
    }
}
