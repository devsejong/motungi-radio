# Isolated GitHub Windows runner only. The upload MSIX remains unsigned.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$inputDir = Join-Path $root 'dist-packages/microsoft-store/input'
$proof = Join-Path $root 'dist-packages/microsoft-store/proof'
New-Item -ItemType Directory -Path $proof -Force | Out-Null
$msix = Get-ChildItem $inputDir -Filter *.msix -Recurse | Select-Object -First 1
if (-not $msix) { throw 'No MSIX artifact' }
$expected = ((Get-Content (Join-Path $msix.DirectoryName 'SHA256SUMS.txt')).Trim() -split '\s+')[0]
if ((Get-FileHash $msix.FullName -Algorithm SHA256).Hash.ToLower() -ne $expected) { throw 'Artifact SHA256 mismatch' }
$cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=5FE78193-5A43-4768-8FA9-0207BF80006C' -KeyUsage DigitalSignature -FriendlyName 'Motungi ephemeral CI test only' -CertStoreLocation Cert:\CurrentUser\My -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3','2.5.29.19={text}')
$copy = Join-Path $env:RUNNER_TEMP 'motungi-ci-test.msix'
Copy-Item $msix.FullName $copy
$signTool = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/*/x64/signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1
& $signTool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $copy
if ($LASTEXITCODE -ne 0) { throw 'CI test signing failed' }
$publicCert = Join-Path $env:RUNNER_TEMP 'motungi-ci-test.cer'
Export-Certificate -Cert $cert -FilePath $publicCert | Out-Null
Import-Certificate -FilePath $publicCert -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
try {
 Add-AppxPackage -Path $copy
 $pkg = Get-AppxPackage -Name 'EA466DAE.395942762A201'
 if (-not $pkg -or $pkg.PackageFamilyName -ne 'EA466DAE.395942762A201_46m7zv2hp1s6j') { throw 'Installed package identity mismatch' }
 Start-Process explorer.exe "shell:AppsFolder\$($pkg.PackageFamilyName)!MotungiRadio"
 Add-Type -AssemblyName System.Drawing
 Add-Type @'
using System;
using System.Runtime.InteropServices;
public class MotungiCapture {
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd,uint msg,IntPtr wp,IntPtr lp);
 public delegate bool EnumProc(IntPtr hwnd,IntPtr data);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback,IntPtr data);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint id);
 public static IntPtr FindWindow(uint process) { IntPtr result=IntPtr.Zero; EnumWindows((h,d)=>{uint id; GetWindowThreadProcessId(h,out id); if(id==process && IsWindowVisible(h)) {result=h; return false;} return true;},IntPtr.Zero);return result;}
 [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left,Top,Right,Bottom; }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd,out RECT rect);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd,IntPtr hdc,uint flags);
}
'@
 $process = $null
 $window = [IntPtr]::Zero
 for ($i=0; $i -lt 40; $i++) {
  Start-Sleep -Milliseconds 500
  $process = Get-Process -Name motungi-radio -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $pkg.InstallLocation 'motungi-radio.exe') } | Select-Object -First 1
  if ($process) { $window = [MotungiCapture]::FindWindow($process.Id); if ($window -ne [IntPtr]::Zero) { break } }
 }
 if (-not $process -or $window -eq [IntPtr]::Zero) { throw 'Packaged app did not show a window' }
 Start-Sleep -Seconds 3
 $rect = New-Object MotungiCapture+RECT
 [MotungiCapture]::GetWindowRect($window,[ref]$rect) | Out-Null
 # Complete the first-run screen with statistics left unchecked. Coordinates are
 # relative to the actual CI app window captured in the preceding smoke run.
 [MotungiCapture]::SetForegroundWindow($window) | Out-Null
 [MotungiCapture]::SetCursorPos([int](($rect.Left+$rect.Right)/2),$rect.Bottom-40) | Out-Null
 [MotungiCapture]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 120
 [MotungiCapture]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Seconds 5
 [MotungiCapture]::GetWindowRect($window,[ref]$rect) | Out-Null
 # Choose the visible second channel (MBC FM4U), then stop its explicit play
 # request before taking the screenshot. No startup/consent event plays audio.
 [MotungiCapture]::SetCursorPos($rect.Left+180,$rect.Top+404) | Out-Null
 [MotungiCapture]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 100
 [MotungiCapture]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 250
 [MotungiCapture]::SetCursorPos($rect.Left+339,$rect.Top+190) | Out-Null
 [MotungiCapture]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 100
 [MotungiCapture]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Seconds 4
 $image = New-Object Drawing.Bitmap(($rect.Right-$rect.Left),($rect.Bottom-$rect.Top))
 $graphics = [Drawing.Graphics]::FromImage($image)
 $hdc=$graphics.GetHdc()
 try { if (-not [MotungiCapture]::PrintWindow($window,$hdc,2)) { throw 'Window capture failed' } }
 finally { $graphics.ReleaseHdc($hdc); $graphics.Dispose() }
 try { $image.Save("$proof/windows-player.png",[Drawing.Imaging.ImageFormat]::Png) } finally { $image.Dispose() }
 # Exercise both dismissal modes on the installed WebView2 player.
 Add-Type -AssemblyName UIAutomationClient
 $rootElement = [System.Windows.Automation.AutomationElement]::FromHandle($window)
 function Find-PlayerControl([string]$name) {
  $condition = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,$name)
  for ($attempt=0; $attempt -lt 15; $attempt++) {
   $element = $rootElement.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$condition)
   if ($element) { return $element }
   Start-Sleep -Milliseconds 300
  }
  throw "Player control not found: $name"
 }
 $gear = Find-PlayerControl '설정'
 $bounds = $gear.Current.BoundingRectangle
 [MotungiCapture]::SetCursorPos([int]($bounds.Left+$bounds.Width/2),[int]($bounds.Top+$bounds.Height/2)) | Out-Null
 [MotungiCapture]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 100
 [MotungiCapture]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 foreach ($expectedState in @('Off','On')) {
  $control = Find-PlayerControl '작업 표시줄에 아이콘 표시'
  $toggle = $control.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
  if ($toggle.Current.ToggleState.ToString() -ne $expectedState) { throw "Unexpected initial checkbox state: $expectedState" }
  $box = $control.Current.BoundingRectangle
  [MotungiCapture]::SetCursorPos([int]($box.Left+$box.Width/2),[int]($box.Top+$box.Height/2)) | Out-Null
  [MotungiCapture]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 100
  [MotungiCapture]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Seconds 2
  if ($toggle.Current.ToggleState.ToString() -eq $expectedState) { throw 'Taskbar setting did not change' }
  Write-Host "Before close checkbox=$($toggle.Current.ToggleState) visible=$([MotungiCapture]::IsWindowVisible($window)) minimized=$([MotungiCapture]::IsIconic($window))"
  $configPaths = @("$env:APPDATA/io.github.devsejong.motungiradio/settings.json","$env:LOCALAPPDATA/Packages/$($pkg.PackageFamilyName)/LocalCache/Roaming/io.github.devsejong.motungiradio/settings.json")
  foreach ($file in $configPaths) {
   if (Test-Path $file) { Write-Host "Saved setting=$((Get-Content -Raw $file | ConvertFrom-Json).showInTaskbar)" }
  }
  $posted = [MotungiCapture]::PostMessage($window,0x10,[IntPtr]::Zero,[IntPtr]::Zero)
  Start-Sleep -Seconds 2
  Write-Host "After close posted=$posted visible=$([MotungiCapture]::IsWindowVisible($window)) minimized=$([MotungiCapture]::IsIconic($window)) alive=$(Get-Process -Id $process.Id -ErrorAction SilentlyContinue | Measure-Object | Select-Object -ExpandProperty Count)"
  if ($expectedState -eq 'Off') {
   if (-not [MotungiCapture]::IsIconic($window) -or -not [MotungiCapture]::IsWindowVisible($window)) { throw 'Expected minimized player' }
   $desktop = [System.Windows.Automation.AutomationElement]::RootElement
   $shell = $desktop.FindFirst([System.Windows.Automation.TreeScope]::Children,[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ClassNameProperty,'Shell_TrayWnd'))
   $buttons = $shell.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
   $radio = $buttons | Where-Object { $_.Current.Name -match '모퉁이|motungi' } | Select-Object -First 1
   if (-not $radio) { throw 'Taskbar button not found: radio' }
   $target = $radio.Current.BoundingRectangle
   Write-Host "Taskbar button found $($radio.Current.Name) $target"
   [MotungiCapture]::SetCursorPos([int]($target.Left+$target.Width/2),[int]($target.Top+$target.Height/2)) | Out-Null
   [MotungiCapture]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
   Start-Sleep -Milliseconds 100
   [MotungiCapture]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
   Start-Sleep -Seconds 1
   if ([MotungiCapture]::IsIconic($window)) { throw 'Player did not restore' }
  } elseif ([MotungiCapture]::IsWindowVisible($window)) { throw 'Expected hidden player' }
 }
 Write-Host 'Taskbar toggle, minimize, restore and tray-only hide passed'
 @("Source workflow run: $env:SOURCE_RUN", "Installed identity: $($pkg.PackageFullName)", "MSIX SHA256: $expected", 'Installed and launched. Audio, login, sleep and upgrade not verified.') | Set-Content "$proof/verification.txt" -Encoding utf8
} finally {
 Get-Process -Name motungi-radio -ErrorAction SilentlyContinue | Stop-Process -Force
 Get-AppxPackage -Name 'EA466DAE.395942762A201' | Remove-AppxPackage
 Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
 Remove-Item "Cert:\LocalMachine\TrustedPeople\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
}
