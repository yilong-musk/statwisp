$ErrorActionPreference = 'Stop'
$target = [IO.Path]::GetFullPath($env:SW_TARGET)
$directory = [IO.Path]::GetDirectoryName($target)
$marker = [IO.Path]::Combine($directory, 'statwisp.portable')
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StatWisp_is1'
$portable = $env:SW_PORTABLE -eq '1'
$payload = $env:SW_PAYLOAD
$stage = [IO.Path]::GetDirectoryName($payload)
if ([IO.Path]::GetFileName($stage) -notlike 'statwisp-*') { throw 'Invalid staging directory' }
$files = @('statwisp-cli.exe', 'statwisp.exe')
if ($env:SW_EDITION -eq 'full') { $files += 'statwisp-rune.exe' }
$start = [Diagnostics.ProcessStartInfo]::new($target)
$start.UseShellExecute = $false
if ($env:SW_CONFIG) { $start.Arguments = [string][char]34 + $env:SW_CONFIG + [char]34 }

function Assert-StatWispRegistration($ExpectedVersion) {
    $record = Get-ItemProperty -LiteralPath $key
    if ($record.Edition -cne $env:SW_EDITION -or $record.DisplayName -cne 'StatWisp' -or $record.DisplayVersion -cne $ExpectedVersion -or
        !$record.InstallLocation -or ![IO.Path]::IsPathRooted($record.InstallLocation) -or
        [IO.Path]::GetFullPath([IO.Path]::Combine($record.InstallLocation, 'statwisp.exe')) -ne $target -or
        [IO.File]::Exists($marker)) {
        throw 'The registered installation does not match the update target'
    }
}

$canRestore = $false
try {
    $parent = Get-Process -Id $env:SW_PARENT -ErrorAction SilentlyContinue
    if ($parent -and !$parent.WaitForExit(30000)) { throw 'StatWisp is still running' }
    if ($portable) {
        if (![IO.File]::Exists($marker) -or
            [IO.File]::Exists([IO.Path]::Combine($directory, 'Uninstall StatWisp.exe')) -or
            [IO.File]::Exists([IO.Path]::Combine($directory, 'unins000.exe'))) {
            throw 'Cannot confirm a portable installation'
        }
    } else {
        Assert-StatWispRegistration $env:SW_CURRENT
    }
    foreach ($name in $files) {
        $file = [IO.Path]::Combine($directory, $name)
        [IO.File]::Open($file, 'Open', 'ReadWrite', 'None').Dispose()
        [IO.File]::Copy($file, [IO.Path]::Combine($stage, "previous-$name"))
    }
    $canRestore = $true
    if ($portable) {
        foreach ($name in $files) {
            [IO.File]::Copy([IO.Path]::Combine($stage, $name), [IO.Path]::Combine($directory, $name), $true)
        }
    } else {
        # NSIS consumes the unquoted remainder of the command line after /D=.
        $arguments = '/S /UPDATE /D=' + $directory
        $setup = Start-Process -FilePath $payload -ArgumentList $arguments -PassThru -Wait
        if ($setup.ExitCode -ne 0) { throw 'Installer failed' }
        Assert-StatWispRegistration $env:SW_VERSION
    }
    $probe = [Diagnostics.ProcessStartInfo]::new($target, '--version')
    $probe.UseShellExecute = $false
    $probe.RedirectStandardOutput = $true
    $check = [Diagnostics.Process]::Start($probe)
    $version = $check.StandardOutput.ReadToEnd().Trim()
    $check.WaitForExit()
    if ($check.ExitCode -ne 0 -or $version -cne ('StatWisp ' + $env:SW_VERSION)) { throw 'Unexpected installed version' }
    $probe.Arguments = '--edition'
    $check = [Diagnostics.Process]::Start($probe)
    $edition = $check.StandardOutput.ReadToEnd().Trim()
    $check.WaitForExit()
    if ($check.ExitCode -ne 0 -or $edition -cne $env:SW_EDITION) { throw 'Unexpected installed edition' }
    [Diagnostics.Process]::Start($start) | Out-Null
    $canRestore = $false
} catch {
    if ($canRestore) {
        foreach ($name in $files) {
            [IO.File]::Copy([IO.Path]::Combine($stage, "previous-$name"), [IO.Path]::Combine($directory, $name), $true)
        }
        $canRestore = $false
        if (!$portable) {
            try {
                Assert-StatWispRegistration $env:SW_VERSION
                Set-ItemProperty -LiteralPath $key -Name DisplayVersion -Value $env:SW_CURRENT
            } catch {
                Write-Warning 'Could not confirm the updated registration for rollback'
            }
        }
    }
    [Diagnostics.Process]::Start($start) | Out-Null
    (New-Object -ComObject WScript.Shell).Popup('StatWisp update failed. Please retry or download the release manually.', 30, 'StatWisp', 16)
    exit 1
} finally {
    if (!$canRestore) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
