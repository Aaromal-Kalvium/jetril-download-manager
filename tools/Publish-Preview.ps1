param([Parameter(Mandatory)][string]$Candidate,[Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = 'Stop'
$version = [int](Get-Content "$PSScriptRoot/preview-version.txt")
$pub=([xml](Get-Content "$PSScriptRoot/jetril-public.xml" -Raw)).RSAKeyValue.Modulus
$candidates=@(Get-ChildItem Cert:\CurrentUser\My | Where-Object {
    $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) -and $_.PublicKey.Oid.Value -eq '1.2.840.113549.1.1.1' -and
        [Convert]::ToBase64String($_.PublicKey.Key.ExportParameters($false).Modulus) -ceq $pub
})
if ($candidates.Count -ne 1) { throw 'Expected exactly one unexpired local Jetril signing certificate matching the pinned key.' }
$cert=$candidates[0]
$thumb=$cert.Thumbprint
New-Item -ItemType Directory -Force $Folder | Out-Null
$file = Join-Path $Folder 'Jetril.exe'
Copy-Item -LiteralPath $Candidate -Destination $file -Force
Set-AuthenticodeSignature -FilePath $file -Certificate $cert -HashAlgorithm SHA256 | Out-Null
if ((Get-AuthenticodeSignature $file).SignerCertificate.Thumbprint -ne $thumb) { throw 'Signing failed' }
$line = "Jetril-Windows-x64 $version " + (Get-FileHash $file).Hash
$key = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($cert)
$sig = $key.SignData([Text.Encoding]::ASCII.GetBytes($line),[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
@($line,[Convert]::ToBase64String($sig)) | Set-Content (Join-Path $Folder 'release.txt') -Encoding ascii
