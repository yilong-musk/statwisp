param([switch]$TestInstall)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Join-Path $PSScriptRoot '..')
$version = (cargo pkgid --locked -p statwisp).Split('#')[-1]
$name = "StatWisp-$version-windows-x86_64"
$out = Join-Path $PWD 'target/dist'
$stage = [System.IO.Directory]::CreateTempSubdirectory("statwisp-")
function Invoke-CheckedProcess($File, $Arguments) {
    $process = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru -Wait
    if ($process.ExitCode -ne 0) { throw "$File exited with $($process.ExitCode)" }
}

try {
    cargo build --release --locked --bin statwisp --target-dir target
    New-Item -ItemType Directory -Force $out | Out-Null
    $archive = "$out/$name.zip"
    Compress-Archive -Path 'target/release/statwisp.exe', 'LICENSE' -DestinationPath $archive -Force
    Expand-Archive -Path $archive -DestinationPath "$stage/portable"
    Invoke-CheckedProcess "$stage/portable/statwisp.exe" '--help'

    $compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    if (!(Test-Path $compiler)) { $compiler = (Get-Command ISCC.exe).Source }
    & $compiler "/DAppVersion=$version" 'packaging/windows.iss'
    if (!$TestInstall) { return }
    $silent = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-'
    Invoke-CheckedProcess "$out/$name-setup.exe" "$silent /DIR=`"$stage\installed`""
    Invoke-CheckedProcess "$stage/installed/statwisp.exe" '--help'
    Invoke-CheckedProcess "$stage/installed/unins000.exe" $silent
    if (Test-Path "$stage/installed/statwisp.exe") { throw 'Uninstall left the executable behind' }
} finally {
    Remove-Item -Recurse -Force $stage
}
