param([string] $OutDir = "$PSScriptRoot\..\out", [switch]$BinariesOnly, [switch]$UpdateBuddyManifest)
if ($BinariesOnly -and $UpdateBuddyManifest) { throw 'Updating Buddy requires a full camera payload.' }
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
        # The camera lives inside the Buddy tree. Source archives work without Git too.
        $hashes = [ordered]@{}
        $files = @('BuddyCameraHost.exe', 'BuddyCameraSource.dll', 'ai/manifest.json')
        $deps = Get-Content -Raw -LiteralPath ai-dependencies.json | ConvertFrom-Json
        $files += @($deps.hashes.PSObject.Properties | ForEach-Object { 'ai/' + $_.Name })
        foreach ($relative in $files) {
            $hashes[$relative] = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $OutDir $relative)).Hash.ToLowerInvariant()
        }
        $manifest = Join-Path (Resolve-Path -LiteralPath $OutDir) 'component-manifest.json'
        $json = @{ hashes = $hashes } | ConvertTo-Json -Depth 4
        [IO.File]::WriteAllText($manifest, $json)
        if ($UpdateBuddyManifest) {
            Copy-Item -LiteralPath $manifest -Destination "$PSScriptRoot\..\..\native-rust\src\devices\component-manifest.json"
        }
    }
} finally { Pop-Location }
