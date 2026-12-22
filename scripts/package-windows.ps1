$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
$env:SRCSTART_HOME = Join-Path $env:TEST_ROOT 'package-home'
$env:SRCSTART_APPS_DIR = Join-Path $env:TEST_ROOT 'package-apps'
$version = (& .\target\release\srcstart.exe --version).Split(' ')[-1]
if ($LASTEXITCODE -ne 0 -or $version -notmatch '^\d+\.\d+\.\d+$') { throw 'Missing version' }
$compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
if (!(Test-Path $compiler)) { $compiler = (Get-Command ISCC.exe).Source }
& $compiler "/DVersion=$version" packaging\windows.iss
if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
$setup = Resolve-Path dist\srcstart-windows-x86_64-setup.exe
$folder = Join-Path $env:TEST_ROOT 'installed manager'
$flags = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-'
# Exercise the per-user installer only in the ephemeral CI account.
if ($env:GITHUB_ACTIONS -eq 'true') {
    $install = Start-Process $setup -ArgumentList "$flags /DIR=`"$folder`"" -PassThru -Wait
    if ($install.ExitCode) { throw 'Install failed' }
    try {
        if ((& "$folder\srcstart.exe" --version).Split(' ')[-1] -ne $version) { throw 'Version mismatch' }
        foreach ($exe in @('srcstart.exe', 'srcstart-runner.exe')) {
            if ((Get-FileHash "$folder\$exe").Hash -ne (Get-FileHash "target\release\$exe").Hash) {
                throw "Installer changed $exe"
            }
        }
    } finally {
        $remove = Start-Process "$folder\unins000.exe" -ArgumentList $flags -Wait -PassThru
        if ($remove.ExitCode -or (Test-Path "$folder\srcstart.exe")) { throw 'Uninstall failed' }
    }
}
Copy-Item target\release\srcstart.exe, target\release\srcstart-runner.exe dist\
Get-ChildItem dist
