# Use the same ZIP layout for the PR rehearsal and the public release.
$ErrorActionPreference = 'Stop'
$stage = 'dist\JapStudio-Windows-x64'
if (Test-Path -LiteralPath $stage) { throw 'Use a clean packaging directory' }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item -LiteralPath 'target\release\daw-gpui.exe' -Destination "$stage\jap-studio.exe"
Copy-Item -LiteralPath 'assets' -Recurse -Destination "$stage\assets"
foreach ($path in @('soundfonts\freepats', 'video-sfx')) {
    $excluded = Join-Path "$stage\assets" $path
    if (Test-Path -LiteralPath $excluded) { Remove-Item -Recurse -Force -LiteralPath $excluded }
}
Copy-Item -LiteralPath 'vendor\guitar-phys-core\LICENSE' -Destination "$stage\assets\GuitarPhys-LICENSE.txt"
Copy-Item -LiteralPath 'README.md','LICENSE' -Destination $stage
Compress-Archive -LiteralPath $stage -DestinationPath 'JapStudio-Windows-x64.zip' -Force
Get-Item 'JapStudio-Windows-x64.zip' | Select-Object Name, Length
