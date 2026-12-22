# Verify the runner's real top-level window, sample its client pixels and send WM_CLOSE.
param([int]$OwnerId, [string]$Screenshot)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NativeWindow {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
}
'@
$runner = Get-Process -Id $OwnerId
$window = $runner.MainWindowHandle
$rect = New-Object 'NativeWindow+Rect'
if (![NativeWindow]::IsWindowVisible($window) -or ![NativeWindow]::GetWindowRect($window, [ref]$rect)) {
    throw 'No visible top-level window'
}
$width = $rect.Right - $rect.Left
$height = $rect.Bottom - $rect.Top
if ($width -lt 300 -or $height -lt 200) { throw 'Unexpected window size' }
$image = [Drawing.Bitmap]::new($width, $height)
$graphics = [Drawing.Graphics]::FromImage($image)
try {
    $dc = $graphics.GetHdc()
    try { $ok = [NativeWindow]::PrintWindow($window, $dc, 2) } finally { $graphics.ReleaseHdc($dc) }
    if (!$ok) { throw 'PrintWindow failed' }
    $image.Save($Screenshot, [Drawing.Imaging.ImageFormat]::Png)
    $min = 1.0
    $max = 0.0
    for ($y = 65; $y -lt $height - 30; $y += 6) {
        for ($x = 30; $x -lt $width - 30; $x += 6) {
            $level = $image.GetPixel($x, $y).GetBrightness()
            $min = [Math]::Min($min, [double]$level)
            $max = [Math]::Max($max, [double]$level)
        }
    }
    if ($max - $min -lt 0.18) { throw 'Blank client area' }
    Write-Output "Visible window $OwnerId, ${width}x$height, brightness $min to $max"
} finally {
    $graphics.Dispose()
    $image.Dispose()
}
if (!$runner.CloseMainWindow()) { throw 'Could not send WM_CLOSE' }
