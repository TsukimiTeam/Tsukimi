$ErrorActionPreference = 'Stop'
$fixtureDirectory = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot 'fixtures'))
[System.IO.Directory]::CreateDirectory($fixtureDirectory) | Out-Null
$privateKey = [System.Security.Cryptography.ECDsa]::Create([System.Security.Cryptography.ECCurve+NamedCurves]::nistP256)
$request = [System.Security.Cryptography.X509Certificates.CertificateRequest]::new('CN=localhost', $privateKey, [System.Security.Cryptography.HashAlgorithmName]::SHA256)
$alternativeNames = [System.Security.Cryptography.X509Certificates.SubjectAlternativeNameBuilder]::new()
$alternativeNames.AddDnsName('localhost')
$alternativeNames.AddIpAddress([System.Net.IPAddress]::Loopback)
$request.CertificateExtensions.Add($alternativeNames.Build())
$request.CertificateExtensions.Add([System.Security.Cryptography.X509Certificates.X509BasicConstraintsExtension]::new($false, $false, 0, $true))
$request.CertificateExtensions.Add([System.Security.Cryptography.X509Certificates.X509KeyUsageExtension]::new([System.Security.Cryptography.X509Certificates.X509KeyUsageFlags]::DigitalSignature, $true))
$usages = [System.Security.Cryptography.OidCollection]::new()
$usages.Add([System.Security.Cryptography.Oid]::new('1.3.6.1.5.5.7.3.1')) | Out-Null
$request.CertificateExtensions.Add([System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($usages, $true))
$certificate = $request.CreateSelfSigned([System.DateTimeOffset]::new(2020, 1, 1, 0, 0, 0, [TimeSpan]::Zero), [System.DateTimeOffset]::new(2040, 1, 1, 0, 0, 0, [TimeSpan]::Zero))
[System.IO.File]::WriteAllBytes((Join-Path $fixtureDirectory 'localhost.der'), $certificate.RawData)
[System.IO.File]::WriteAllBytes((Join-Path $fixtureDirectory 'localhost-key.der'), $privateKey.ExportPkcs8PrivateKey())
$certificate.Dispose()
$privateKey.Dispose()
Write-Output 'Generated loopback fixture certificate and public test private key; no certificate store was changed.'
