param([string]$Package,[string]$PreviousExe)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/install-preview.ps1"
$public = Get-Content "$PSScriptRoot/jetril-public.xml" -Raw
$v = [int](Get-Content "$PSScriptRoot/preview-version.txt")
$dir = Join-Path $env:TEMP ([guid]::NewGuid().ToString())
$feed = Join-Path $dir 'updates'
New-Item -ItemType Directory $feed | Out-Null
$target = Join-Path $dir 'Jetril-Latest.exe'
$manifest = Join-Path $feed 'release.txt'
$file = Join-Path $feed 'Jetril.exe'
if ($PreviousExe) { Copy-Item -LiteralPath $PreviousExe -Destination $target } else { Set-Content $target 'old' }
$assets = @(@{name='release.txt';size=512},@{name='Jetril.exe';size=48MB})
$releases = @(@{tag_name='preview-40';assets=$assets;draft=$true},@{tag_name='preview-39';assets=@()},@{tag_name='preview-38';assets=$assets},@{tag_name='preview-37';assets=$assets})
if ((Get-PreviewVersion $releases 33) -ne 38 -or (Get-PreviewVersion $releases 38) -ne 0) { throw 'Release filtering failed' }
$original = (Get-FileHash $target).Hash
$lines = Get-Content "$Package/release.txt"
@($lines[0].Replace(" $v "," 999999 "),$lines[1]) | Set-Content $manifest -Encoding ascii
try { Install-Preview $target ($v-1) $public 0; throw 'accepted forged version' }
catch { if ($_.Exception.Message -ne 'Release signature rejected') { throw } }
Copy-Item "$Package/release.txt" $manifest -Force
Set-Content $file 'bad'
try { Install-Preview $target ($v-1) $public 0; throw 'accepted corrupted exe' }
catch { if ($_.Exception.Message -ne 'Package hash rejected') { throw } }
if ((Get-FileHash $target).Hash -ne $original) { throw 'changed target' }
Copy-Item "$Package/Jetril.exe" $file -Force
Check-Preview $target ($v-1) $public 0 $false
if ((Get-FileHash $target).Hash -ne (Get-FileHash $file).Hash) { throw 'replacement failed' }
if ((Get-FileHash "$dir/backup/*.exe").Hash -ne $original) { throw 'backup failed' }
if ((Install-Preview $target ($v+1) $public 0) -notlike 'No newer*') { throw 'downgrade accepted' }
$backup=(Get-ChildItem "$dir/backup/*.exe").FullName
try { & "$PSScriptRoot/Restore-Preview.ps1" $target $backup ('0'*64); throw 'Accepted wrong backup' }
catch { if ($_.Exception.Message -ne 'Backup hash rejected') { throw } }
& "$PSScriptRoot/Restore-Preview.ps1" $target $backup $original
if ((Get-FileHash $target).Hash -ne $original -or (Get-FileHash "$dir/backup/Before-restore-*.exe").Hash -ne (Get-FileHash $file).Hash) { throw 'Rollback failed' }
Remove-Item -LiteralPath $dir -Recurse
'Signature, corruption, replacement, backup and downgrade checks passed.'
