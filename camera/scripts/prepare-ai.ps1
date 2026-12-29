param([Parameter(Mandatory=$true)][string]$OutDir, [string]$CacheDirectory = (Join-Path $PSScriptRoot '..\work\ai-deps'))
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$manifest = Get-Content -LiteralPath (Join-Path $root 'ai-dependencies.json') -Raw | ConvertFrom-Json
New-Item -ItemType Directory -Force $CacheDirectory,$OutDir | Out-Null
$cache = (Resolve-Path -LiteralPath $CacheDirectory).Path
$destination = (Resolve-Path -LiteralPath $OutDir).Path
function Get-VerifiedFile([string]$Url,[string]$File,[string]$Hash) {
  if (!(Test-Path -LiteralPath $File)) { Invoke-WebRequest -Uri $Url -OutFile $File }
  if ((Get-FileHash -LiteralPath $File).Hash.ToLowerInvariant() -ne $Hash) { throw "AI dependency hash mismatch: $File" }
}
$archive = Join-Path $cache 'onnxruntime.zip'
Get-VerifiedFile $manifest.runtime.url $archive $manifest.runtime.sha256
$runtime = Join-Path $cache 'runtime\onnxruntime-win-x64-1.31.0'
if (!(Test-Path -LiteralPath (Join-Path $runtime 'include\onnxruntime_cxx_api.h'))) { Expand-Archive -LiteralPath $archive -DestinationPath (Join-Path $cache 'runtime') -Force }
$model = Join-Path $cache 'person-segmentation.onnx'
Get-VerifiedFile $manifest.model.url $model $manifest.model.sha256
$license = Join-Path $cache 'model-LICENSE.txt'
if (!(Test-Path -LiteralPath $license)) { Invoke-WebRequest -Uri $manifest.model.licenseUrl -OutFile $license }
Copy-Item -LiteralPath (Join-Path $runtime 'lib\onnxruntime.dll'),(Join-Path $runtime 'lib\onnxruntime_providers_shared.dll'),$model -Destination $destination -Force
Copy-Item -LiteralPath (Join-Path $runtime 'LICENSE') -Destination (Join-Path $destination 'ONNX-RUNTIME-LICENSE.txt') -Force
Copy-Item -LiteralPath (Join-Path $runtime 'ThirdPartyNotices.txt') -Destination (Join-Path $destination 'ONNX-RUNTIME-NOTICES.txt') -Force
Copy-Item -LiteralPath $license -Destination (Join-Path $destination 'PERSON-MODEL-LICENSE.txt') -Force
foreach ($entry in $manifest.hashes.PSObject.Properties) {
  if ((Get-FileHash -LiteralPath (Join-Path $destination $entry.Name)).Hash.ToLowerInvariant() -ne $entry.Value) { throw "AI payload mismatch: $($entry.Name)" }
}
$hashes = @{}
foreach ($file in Get-ChildItem -LiteralPath $destination -File) { if($file.Name -ne 'manifest.json') { $hashes[$file.Name]=(Get-FileHash -LiteralPath $file.FullName).Hash.ToLowerInvariant() } }
@{runtime=$manifest.runtime;model=$manifest.model;hashes=$hashes} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $destination 'manifest.json') -Encoding utf8
[pscustomobject]@{ IncludeDirectory=(Join-Path $runtime 'include'); AiDirectory=$destination }
