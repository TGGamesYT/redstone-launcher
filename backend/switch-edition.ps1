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
# Pinned icons (taskbar, Start) of the old edition: a file each in the pin
# folders, pointing at the old program. Kept here, so that once it is gone
# they can be pointed at the new one instead of being left dead while the new
# edition gets a taskbar button of its own.
$pinDirs = @("$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar", "$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\StartMenu")
$wsh = New-Object -ComObject WScript.Shell
$pins = @(foreach ($d in $pinDirs) {
  Get-ChildItem -LiteralPath $d -Filter *.lnk -ErrorAction SilentlyContinue | Where-Object {
    try { [IO.Path]::GetFullPath($wsh.CreateShortcut($_.FullName).TargetPath) -ieq [IO.Path]::GetFullPath($oldExe) } catch { $false }
  } | ForEach-Object { @{ Path = $_.FullName; Bytes = [IO.File]::ReadAllBytes($_.FullName) } }
})
Say "pinned icons of the old edition: $($pins.Count)"
# A shortcut's AppUserModelID: what Windows matches a running window's
# taskbar button to a pinned icon by. WScript.Shell cannot reach it.
Add-Type -ErrorAction SilentlyContinue -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class RlAumid {
  [StructLayout(LayoutKind.Sequential)] public struct PK { public Guid f; public uint p; }
  [StructLayout(LayoutKind.Explicit, Size=24)] public struct PV { [FieldOffset(0)] public ushort vt; [FieldOffset(8)] public IntPtr p; }
  [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  public interface IPS { int GetCount(out uint c); int GetAt(uint i, out PK k); int GetValue(ref PK k, out PV v); int SetValue(ref PK k, ref PV v); int Commit(); }
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] static extern int SHGetPropertyStoreFromParsingName(string path, IntPtr bc, int flags, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IPS s);
  static PK Key() { PK k; k.f = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"); k.p = 5; return k; }
  public static string Get(string f) { Guid g = typeof(IPS).GUID; IPS s; if (SHGetPropertyStoreFromParsingName(f, IntPtr.Zero, 0, ref g, out s) != 0) return null; PK k = Key(); PV v; s.GetValue(ref k, out v); return v.vt == 31 ? Marshal.PtrToStringUni(v.p) : null; }
  public static bool Set(string f, string id) { Guid g = typeof(IPS).GUID; IPS s; if (SHGetPropertyStoreFromParsingName(f, IntPtr.Zero, 2, ref g, out s) != 0) return false; PK k = Key(); PV v = new PV(); v.vt = 31; v.p = Marshal.StringToCoTaskMemUni(id); int r = s.SetValue(ref k, ref v); Marshal.FreeCoTaskMem(v.p); return r == 0 && s.Commit() == 0; }
}
'@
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
# The old edition's pins, now the new one's: same place, pointing at the new
# program, with the app ID of the new edition's own shortcut.
if ($pins.Count -gt 0) {
  $own = Get-ChildItem -LiteralPath "$env:APPDATA\Microsoft\Windows\Start Menu\Programs", "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter *.lnk -ErrorAction SilentlyContinue |
    Where-Object { try { [IO.Path]::GetFullPath($wsh.CreateShortcut($_.FullName).TargetPath) -ieq [IO.Path]::GetFullPath($new) } catch { $false } } | Select-Object -First 1
  $id = if ($own) { [RlAumid]::Get($own.FullName) } else { $null }
  foreach ($pin in $pins) {
    try {
      if (-not (Test-Path -LiteralPath $pin.Path)) { [IO.File]::WriteAllBytes($pin.Path, $pin.Bytes) }
      $l = $wsh.CreateShortcut($pin.Path)
      $l.TargetPath = $new; $l.WorkingDirectory = (Split-Path $new); $l.IconLocation = "$new,0"; $l.Save()
      $set = if ($id) { [RlAumid]::Set($pin.Path, $id) } else { $false }
      Say "pin $($pin.Path) -> $new (app id $id, set: $set)"
    } catch { Say "pin $($pin.Path) failed: $($_.Exception.Message)" }
  }
}
Say "starting $new"
Start-Process -FilePath $new
Remove-Item -LiteralPath $installer -ErrorAction SilentlyContinue
