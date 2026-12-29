param([string]$SourceDir = (Join-Path $PSScriptRoot '..\out'), [switch]$Uninstall)
$ErrorActionPreference = 'Stop'
if ($Uninstall) {
  # Run this branch elevated. Retain versioned binaries for rollback.
  $key = 'HKLM:\Software\Classes\CLSID\{92449F29-F0C0-48FA-A725-5F51EB1D9486}\InprocServer32'
  if (Test-Path $key) {
    $dll = (Get-Item $key).GetValue('')
    $p = Start-Process "$env:SystemRoot\System32\regsvr32.exe" -ArgumentList '/s', '/u', ('"' + $dll + '"') -PassThru -Wait
    if ($p.ExitCode) { throw 'Camera unregistration failed. Run elevated and stop camera output first.' }
  }
} else {
  & (Join-Path $SourceDir 'BuddyCameraHost.exe') --install
  if ($LASTEXITCODE) { throw 'Camera installation failed or was canceled.' }
}
