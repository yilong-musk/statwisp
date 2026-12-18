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

function Test-StatWisp($File) {
    Invoke-CheckedProcess $File '--help'
    $output = Join-Path $stage 'version.txt'
    $process = Start-Process -FilePath $File -ArgumentList '--version' -RedirectStandardOutput $output -PassThru -Wait
    $actual = (Get-Content -Raw $output).TrimEnd()
    if ($process.ExitCode -ne 0 -or $actual -cne "StatWisp $version") {
        throw "Expected StatWisp $version from $File, got '$actual'"
    }
}

try {
    cargo build --release --locked --bin statwisp --target-dir target
    New-Item -ItemType Directory -Force $out | Out-Null
    $archive = "$out/$name.zip"
    $marker = Join-Path $stage 'statwisp.portable'
    Set-Content -LiteralPath $marker -Value 'StatWisp portable' -Encoding ascii
    Compress-Archive -Path 'target/release/statwisp.exe', 'LICENSE', $marker -DestinationPath $archive -Force
    Expand-Archive -Path $archive -DestinationPath "$stage/portable"
    Test-StatWisp "$stage/portable/statwisp.exe"
    if (!(Test-Path -LiteralPath "$stage/portable/statwisp.portable" -PathType Leaf)) {
        throw 'Missing portable update marker'
    }

    $nsis = "$stage/nsis.zip"
    curl.exe -fsSL --retry 3 -o $nsis 'https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13.zip'
    if ((Get-FileHash $nsis -Algorithm SHA256).Hash -ne 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8') {
        throw 'NSIS archive checksum mismatch'
    }
    Expand-Archive -Path $nsis -DestinationPath $stage
    & "$stage/nsis-3.13/makensis.exe" /WX "/DAppVersion=$version" 'packaging/windows.nsi'
    $setup = "$out/$name-setup.exe"
    Get-Item 'target/release/statwisp.exe', $archive, $setup | Select-Object Name, Length
    if (!$TestInstall) { return }

    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StatWisp_is1'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'StatWisp.lnk'
    if ((Test-Path $key) -or (Test-Path $shortcut)) {
        throw 'Run installation checks under a user without an existing StatWisp installation.'
    }
    $installed = Join-Path $stage ('StatWisp Test ' + [char]0x6D4B + [char]0x8BD5)
    Invoke-CheckedProcess $setup "/S /D=$installed"
    Test-StatWisp "$installed/statwisp.exe"
    $registered = Get-ItemProperty -LiteralPath $key
    if ($registered.InstallLocation -ne $installed -or $registered.DisplayVersion -cne $version) {
        throw 'Incorrect initial StatWisp registration'
    }

    $wrong = Join-Path $stage 'Wrong directory'
    $rejected = Start-Process -FilePath $setup -ArgumentList "/S /UPDATE /D=$wrong" -PassThru -Wait
    if ($rejected.ExitCode -eq 0 -or (Test-Path -LiteralPath $wrong)) {
        throw 'Installer accepted a mismatched update directory'
    }

    $update = Join-Path $stage 'statwisp-update'
    New-Item -ItemType Directory -Path $update | Out-Null
    Copy-Item -LiteralPath $setup -Destination "$update/setup.exe"
    Set-ItemProperty -LiteralPath $key -Name DisplayVersion -Value '0.0.0'
    $helper = [Diagnostics.ProcessStartInfo]::new("$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe")
    $helper.UseShellExecute = $false
    foreach ($arg in '-NoProfile', '-NonInteractive', '-Command', (Get-Content -Raw 'crates/statwisp/src/updater/install.ps1')) {
        $helper.ArgumentList.Add($arg)
    }
    $helper.Environment['SW_PARENT'] = [string]$rejected.Id
    $helper.Environment['SW_TARGET'] = Join-Path $installed 'statwisp.exe'
    $helper.Environment['SW_PAYLOAD'] = Join-Path $update 'setup.exe'
    $helper.Environment['SW_CURRENT'] = '0.0.0'
    $helper.Environment['SW_VERSION'] = $version
    $helper.Environment['SW_PORTABLE'] = '0'
    $helper.Environment['SW_CONFIG'] = '--version'
    $process = [Diagnostics.Process]::Start($helper)
    $process.WaitForExit()
    if ($process.ExitCode -ne 0 -or (Test-Path -LiteralPath $update)) {
        throw 'In-app update helper failed'
    }
    Test-StatWisp "$installed/statwisp.exe"
    $registered = Get-ItemProperty -LiteralPath $key
    if ($registered.InstallLocation -ne $installed -or $registered.DisplayVersion -cne $version -or
        $registered.DisplayIcon -ne (Join-Path $installed 'statwisp.exe') -or !(Test-Path $shortcut)) {
        throw 'Missing or incorrect StatWisp registration after update'
    }
    Invoke-CheckedProcess "$installed/Uninstall StatWisp.exe" "/S _?=$installed"
    if ((Test-Path "$installed/statwisp.exe") -or (Test-Path $key) -or (Test-Path $shortcut)) {
        throw 'Uninstall left StatWisp files or registration behind'
    }
} finally {
    Remove-Item -Recurse -Force $stage
}
