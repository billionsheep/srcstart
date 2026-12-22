# Check the fields through Windows Script Host, then have the shell open the .lnk.
param([Parameter(Mandatory)][string]$Shortcut, [Parameter(Mandatory)][string]$Bundle)
$ErrorActionPreference = 'Stop'
if (!(Test-Path -LiteralPath $Shortcut -PathType Leaf)) { throw 'Missing desktop shortcut' }
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut)
$runner = Join-Path $Bundle 'srcstart-runner.exe'
$icon = Join-Path $Bundle 'AppIcon.ico'
if ($link.TargetPath -ne $runner -or $link.Arguments) { throw 'Unexpected target or arguments' }
if ($link.WorkingDirectory -ne $Bundle) { throw 'Wrong working directory' }
if (($link.IconLocation -replace ',\s*0$', '') -ne $icon) { throw 'Wrong icon' }
Write-Output "Shell link verified: $Shortcut -> $runner"
$process = Start-Process -FilePath $Shortcut -PassThru
if (!$process -or $process.Path -ne $runner) { throw 'Shell did not start the bundled runner' }
$process.WaitForExit()
exit $process.ExitCode
