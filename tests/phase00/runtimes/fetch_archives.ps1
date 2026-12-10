param(
    [ValidateSet('All', 'Redis')]
    [string]$Selection = 'All'
)

$ErrorActionPreference = 'Stop'
$archives = [ordered]@{
    'Redis-8.12.1-Windows-x64-msys2.zip' = 'https://github.com/redis-windows/redis-windows/releases/download/8.12.1/Redis-8.12.1-Windows-x64-msys2.zip'
    'node-v24.14.1-win-x64.zip' = 'https://nodejs.org/dist/v24.14.1/node-v24.14.1-win-x64.zip'
    'MinGit-2.56.1.2-64-bit.zip' = 'https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip'
    'pnpm-10.32.1.tgz' = 'https://registry.npmjs.org/pnpm/-/pnpm-10.32.1.tgz'
    'chrome-headless-shell-win64.zip' = 'https://storage.googleapis.com/chrome-for-testing-public/158.0.8127.107/win64/chrome-headless-shell-win64.zip'
}
$cache = Join-Path ([IO.Path]::GetTempPath()) "tsukimi-phase00-assets-$([guid]::NewGuid().ToString('N'))"
$null = New-Item -Path $cache -ItemType Directory -ErrorAction Stop

foreach ($entry in $archives.GetEnumerator()) {
    if ($Selection -eq 'Redis' -and $entry.Key -notlike 'Redis-*') { continue }
    $target = Join-Path $cache $entry.Key
    $downloaded = $false
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        & curl.exe --fail --silent --show-error --location --proto '=https' --proto-redir '=https' `
            --max-redirs 5 --connect-timeout 15 --max-time 240 --max-filesize 157286400 `
            --continue-at - --output $target $entry.Value
        if ($LASTEXITCODE -eq 0) { $downloaded = $true; break }
        if ($LASTEXITCODE -notin 6, 7, 18, 28, 55, 56) { break }
    }
    if (-not $downloaded) { throw "Download failed for $($entry.Key); isolated cache: $cache" }
}

Write-Output $cache
