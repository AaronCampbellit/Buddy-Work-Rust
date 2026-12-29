param([string] $OutDir = "$PSScriptRoot\..\out", [switch]$BinariesOnly)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    cargo rustc --locked --release --lib -- -C target-feature=+crt-static
    if ($LASTEXITCODE) { throw 'Media source build failed' }
    cargo rustc --locked --release --bin BuddyCameraHost -- -C target-feature=+crt-static
    if ($LASTEXITCODE) { throw 'Host build failed' }
    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
    Copy-Item -LiteralPath target\release\BuddyCameraHost.exe,target\release\BuddyCameraSource.dll -Destination $OutDir
    if (!$BinariesOnly) {
        & "$PSScriptRoot\prepare-ai.ps1" -OutDir (Join-Path $OutDir 'ai') | Out-Null
        if (Test-Path .git) {
            $revision = git rev-parse HEAD
            if ($LASTEXITCODE -or $revision -notmatch '^[0-9a-f]{40}$') { throw 'Cannot identify camera revision' }
            $hashes = [ordered]@{}
            $files = @('BuddyCameraHost.exe', 'BuddyCameraSource.dll', 'ai/manifest.json')
            $deps = Get-Content -Raw -LiteralPath ai-dependencies.json | ConvertFrom-Json
            $files += @($deps.hashes.PSObject.Properties | ForEach-Object { 'ai/' + $_.Name })
            foreach ($relative in $files) {
                $hashes[$relative] = (Get-FileHash -LiteralPath (Join-Path $OutDir $relative)).Hash.ToLowerInvariant()
            }
            $meta = [ordered]@{
                repository = 'https://github.com/AaronCampbellit/buddy-virtual-camera.git'
                commit = $revision
                hashes = $hashes
            }
            [IO.File]::WriteAllText((Join-Path (Resolve-Path $OutDir) 'component-manifest.json'), ($meta | ConvertTo-Json -Depth 4))
        }
    }
} finally { Pop-Location }
