//! Opprydding etter omdøpingen Privat Desktop -> Artex (0.15.29).
//! Installasjonsprogrammet skal fjerne den gamle installasjonen, men hvis det
//! feilet (eller det gamle ikonet/navnet henger igjen) rydder appen selv ved
//! oppstart: gammel avinstallering (stille, innstillinger beholdes), gammel
//! oppstartsverdi, gamle snarveier, og oppfrisking av Windows' ikon-cache.
//! Gjør ingenting hvis det ikke finnes noe gammelt.

#[cfg(windows)]
pub fn start() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(45));
        let cur = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let script = r#"
$ErrorActionPreference='SilentlyContinue'
$cur = $args[0]
$changed = $false
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Privat Desktop'
if (Test-Path $k) {
  $p = Get-ItemProperty $k
  $loc = "$($p.InstallLocation)".Trim('"')
  $un = "$($p.UninstallString)"
  if ($un -and $loc -and -not $cur.StartsWith($loc, 'OrdinalIgnoreCase')) {
    Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith($loc, 'OrdinalIgnoreCase') } | Stop-Process -Force
    Start-Process -FilePath 'cmd.exe' -ArgumentList "/c $un /S _?=$loc" -WindowStyle Hidden -Wait
    Remove-Item "$loc\uninstall.exe" -Force
    Remove-Item $loc -Recurse -Force
  }
  Remove-Item $k -Recurse -Force
  $changed = $true
}
$r = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (Get-ItemProperty $r -Name 'Privat Desktop') { Remove-ItemProperty $r -Name 'Privat Desktop'; $changed = $true }
$lnks = @("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Privat Desktop.lnk","$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Privat Desktop\Privat Desktop.lnk","$([Environment]::GetFolderPath('Desktop'))\Privat Desktop.lnk")
foreach ($l in $lnks) { if (Test-Path $l) { Remove-Item $l -Force; $changed = $true } }
# Old Privat Desktop's WebView2 browser can outlive the old app (it is not under the app's install folder,
# so the kill above misses it). Orphaned = its parent process is gone and it belongs to another exe than us.
$me = [IO.Path]::GetFileName($cur)
$alive = @{}; Get-Process | ForEach-Object { $alive[[int]$_.Id] = 1 }
Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object {
  -not $alive.ContainsKey([int]$_.ParentProcessId) -and $_.CommandLine -match 'webview-exe-name=' -and $_.CommandLine -notmatch [regex]::Escape("webview-exe-name=$me")
} | ForEach-Object { & taskkill.exe /PID $_.ProcessId /T /F | Out-Null }
if ($changed) { & ie4uinit.exe -show; & ie4uinit.exe -ClearIconCache }
"#;
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!("& {{ {script} }} '{}'", cur.replace('\'', "''")))
            .creation_flags(0x0800_0000)
            .status();
    });
}

#[cfg(not(windows))]
pub fn start() {}
