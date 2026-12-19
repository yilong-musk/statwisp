param([switch]$TestInstall)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Join-Path $PSScriptRoot '..')
$version = (cargo pkgid --locked -p statwisp).Split('#')[-1]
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

function Test-Desktop($Directory, $Edition) {
    Test-StatWisp "$Directory/statwisp.exe"
    Test-StatWisp "$Directory/statwisp-cli.exe"
    $hasRune = Test-Path -LiteralPath "$Directory/statwisp-rune.exe" -PathType Leaf
    if ($hasRune -ne ($Edition -eq 'full')) { throw "Incorrect Rune payload for $Edition" }
    $output = Join-Path $stage 'edition.txt'
    $process = Start-Process -FilePath "$Directory/statwisp.exe" -ArgumentList '--edition' -RedirectStandardOutput $output -PassThru -Wait
    if ($process.ExitCode -ne 0 -or (Get-Content -Raw $output).TrimEnd() -cne $Edition) {
        throw "Incorrect desktop edition in $Directory"
    }
}

function Build-Desktop($Edition) {
    $name = "StatWisp-$version-$Edition-windows-x86_64"
    $files = @('target/release/statwisp.exe', 'target/release/statwisp-cli.exe', 'LICENSE')
    if ($Edition -eq 'full') {
        cargo build --release --locked --manifest-path crates/statwisp-rune/Cargo.toml --target-dir target
        cargo build --release --locked --features full --bin statwisp --target-dir target
        $files += @('target/release/statwisp-rune.exe', 'crates/statwisp-rune/RUNE-*')
    } else {
        cargo build --release --locked --bin statwisp --target-dir target
    }
    $archive = "$out/$name.zip"
    $marker = Join-Path $stage 'statwisp.portable'
    Set-Content -LiteralPath $marker -Value 'StatWisp portable' -Encoding ascii
    $files += $marker
    Compress-Archive -Path $files -DestinationPath $archive -Force
    Expand-Archive -Path $archive -DestinationPath "$stage/$Edition-portable"
    Test-Desktop "$stage/$Edition-portable" $Edition
    if (!(Test-Path -LiteralPath "$stage/$Edition-portable/statwisp.portable" -PathType Leaf)) {
        throw 'Missing portable update marker'
    }

    & "$stage/nsis-3.13/makensis.exe" /WX "/DAppVersion=$version" "/DEdition=$Edition" 'packaging/windows.nsi'
    $setup = "$out/$name-setup.exe"
    Get-Item 'target/release/statwisp.exe', $archive, $setup | Select-Object Name, Length
    if (!$TestInstall) { return }

    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StatWisp_is1'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'StatWisp.lnk'
    if ((Test-Path $key) -or (Test-Path $shortcut)) {
        throw 'Run installation checks under a user without an existing StatWisp installation.'
    }
    $installed = Join-Path $stage ('StatWisp Test ' + $Edition + ' ' + [char]0x6D4B + [char]0x8BD5)
    Invoke-CheckedProcess $setup "/S /D=$installed"
    Test-Desktop $installed $Edition
    $registered = Get-ItemProperty -LiteralPath $key
    if ($registered.InstallLocation -ne $installed -or $registered.DisplayVersion -cne $version -or $registered.Edition -cne $Edition) {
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
    $helper.Environment['SW_EDITION'] = $Edition
    $helper.Environment['SW_CURRENT'] = '0.0.0'
    $helper.Environment['SW_VERSION'] = $version
    $helper.Environment['SW_PORTABLE'] = '0'
    $helper.Environment['SW_CONFIG'] = '--version'
    $process = [Diagnostics.Process]::Start($helper)
    $process.WaitForExit()
    if ($process.ExitCode -ne 0 -or (Test-Path -LiteralPath $update)) {
        throw 'In-app update helper failed'
    }
    Test-Desktop $installed $Edition
    $registered = Get-ItemProperty -LiteralPath $key
    if ($registered.InstallLocation -ne $installed -or $registered.DisplayVersion -cne $version -or
        $registered.DisplayIcon -ne (Join-Path $installed 'statwisp.exe') -or !(Test-Path $shortcut)) {
        throw 'Missing or incorrect StatWisp registration after update'
    }
    Invoke-CheckedProcess "$installed/Uninstall StatWisp.exe" "/S _?=$installed"
    if ((Test-Path "$installed/statwisp*.exe") -or (Test-Path $key) -or (Test-Path $shortcut)) {
        throw 'Uninstall left StatWisp files or registration behind'
    }
}

try {
    New-Item -ItemType Directory -Force $out | Out-Null
    cargo build --release --locked --no-default-features --features cli --bin statwisp-cli --target-dir target
    $cli = "$out/StatWisp-$version-cli-windows-x86_64.zip"
    Compress-Archive -Path 'target/release/statwisp-cli.exe', 'LICENSE' -DestinationPath $cli -Force
    Expand-Archive -Path $cli -DestinationPath "$stage/cli"
    Test-StatWisp "$stage/cli/statwisp-cli.exe"
    $nsis = "$stage/nsis.zip"
    curl.exe -fsSL --retry 3 -o $nsis 'https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13.zip'
    if ((Get-FileHash $nsis -Algorithm SHA256).Hash -ne 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8') {
        throw 'NSIS archive checksum mismatch'
    }
    Expand-Archive -Path $nsis -DestinationPath $stage
    Build-Desktop 'lite'
    Build-Desktop 'full'
} finally {
    Remove-Item -Recurse -Force $stage
}
