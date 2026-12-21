param(
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory)][string]$Backup,
    [Parameter(Mandatory)][ValidatePattern('^[A-Fa-f0-9]{64}$')][string]$ExpectedHash
)
$ErrorActionPreference = 'Stop'
$Target = (Resolve-Path -LiteralPath $Target).ProviderPath
$Backup = (Resolve-Path -LiteralPath $Backup).ProviderPath
$dir = Split-Path -Parent $Target
if ((Split-Path -Parent $Backup) -ne (Join-Path $dir 'backup') -or $Backup -notlike '*.exe' -or $Target -notlike '*.exe') { throw 'Expected an executable in the Jetril backup directory' }
$id = [guid]::NewGuid().ToString()
$stage = Join-Path $dir "$id.tmp"
$displaced = Join-Path (Split-Path -Parent $Backup) "Before-restore-$id.exe"
try {
    [IO.File]::Copy($Backup,$stage)
    if ((Get-FileHash -LiteralPath $stage).Hash -ne $ExpectedHash) { throw 'Backup hash rejected' }
    [IO.File]::Replace($stage,$Target,$displaced)
    try {
        if ((Get-FileHash -LiteralPath $Target).Hash -ne $ExpectedHash) { throw 'Restore verification failed' }
    } catch {
        [IO.File]::Replace($displaced,$Target,$stage)
        throw
    }
    "Restored verified executable. Previous file retained at $displaced"
} finally {
    if ([IO.File]::Exists($stage)) { [IO.File]::Delete($stage) }
}
