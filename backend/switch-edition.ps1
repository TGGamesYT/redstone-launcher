$ErrorActionPreference = 'Continue'
$log = Join-Path $env:TEMP 'redstone-launcher-install.log'
function Say($m) { Add-Content -LiteralPath $log -Value ((Get-Date -Format s) + ' ' + $m) }
# Switching editions on Windows (Settings > Update channel): the other
# edition's installer, run silently once the launcher has quit; then the
# edition switched away from uninstalled, quietly, and the new one started.
# The data folder is shared and stays. Written to %TEMP%\redstone-launcher-install.log.
$installer = '@INSTALLER@'; $oldExe = '@OLDEXE@'; $switching = $true
$oldDir = [IO.Path]::GetDirectoryName($oldExe).TrimEnd('\')
Say "start: $installer (switching: $switching, from $oldExe)"
Wait-Process -Id @PID@ -Timeout 90 -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
function Entries {
  'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall' |
    ForEach-Object { Get-ChildItem $_ -ErrorAction SilentlyContinue } |
    ForEach-Object { Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue } |
    Where-Object { $_.DisplayName -like 'Redstone Launcher*' }
}
function Split-Cmd($c) {
  $c = "$c".Trim()
  if ($c -match '^"([^"]+)"\s*(.*)$') { return @($Matches[1], $Matches[2]) }
  if ($c -match '^(.+?\.exe)\s*(.*)$') { return @($Matches[1], $Matches[2]) }
  return @($c, '')
}
function DirOf($e) {
  $d = if ($e.InstallLocation) { "$($e.InstallLocation)".Trim('"') } else { Split-Path (Split-Cmd $e.UninstallString)[0] }
  if ($d) { $d.TrimEnd('\') }
}
# The other edition's program: in an install folder other than this one's,
# the one just written if more than one is found.
function NewExe {
  $found = foreach ($e in Entries) {
    $d = DirOf $e
    if (-not $d -or $d -ieq $oldDir -or -not (Test-Path -LiteralPath $d)) { continue }
    Get-ChildItem -LiteralPath $d -Filter *.exe -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch 'uninst' }
  }
  $x = $found | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if ($x) { return $x.FullName }
  return $null
}
$p = Start-Process -FilePath $installer -ArgumentList '/S' -Wait -PassThru
Say "installer exit code $($p.ExitCode)"
if (-not $switching) { Say "starting $oldExe"; Start-Process -FilePath $oldExe; exit 0 }
$new = NewExe
if (-not $new) { Say 'the new edition was not found after installing; starting this one again'; Start-Process -FilePath $oldExe; exit 1 }
$old = Entries | Where-Object { (DirOf $_) -ieq $oldDir } | Select-Object -First 1
if ($old) {
  $u = if ($old.QuietUninstallString) { Split-Cmd $old.QuietUninstallString } else { $s = Split-Cmd $old.UninstallString; @($s[0], ($s[1] + ' /S').Trim()) }
  Say "uninstalling the old edition: $($u[0]) $($u[1])"
  if ($u[1]) { Start-Process -FilePath $u[0] -ArgumentList $u[1] -Wait } else { Start-Process -FilePath $u[0] -Wait }
  for ($n = 0; $n -lt 120 -and (Test-Path -LiteralPath $oldExe); $n++) { Start-Sleep -Milliseconds 500 }
  Say "old edition gone: $(-not (Test-Path -LiteralPath $oldExe))"
  # Both editions' shortcuts are called Redstone Launcher, and the old one's
  # uninstaller has just removed them: installed again, quietly, to put back
  # the new one's.
  Start-Process -FilePath $installer -ArgumentList '/S' -Wait
} else { Say 'no uninstall entry for the old edition; left as it is' }
Say "starting $new"
Start-Process -FilePath $new
Remove-Item -LiteralPath $installer -ErrorAction SilentlyContinue
