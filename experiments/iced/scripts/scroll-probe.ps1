# 虚拟列表滚动探针：启动 --page virtual-list 的真实窗口，向窗口投递 WM_MOUSEWHEEL，
# 读取应用 stdout 里的 SCROLL 行，确认 iced scrollable 的 on_scroll 把偏移送回应用状态。
# 运行：pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/scroll-probe.ps1

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Win32Scroll {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int count);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    public static List<IntPtr> ForProcess(uint pid) {
        var result = new List<IntPtr>();
        EnumWindows(delegate(IntPtr h, IntPtr l) {
            uint p;
            GetWindowThreadProcessId(h, out p);
            if (p == pid) result.Add(h);
            return true;
        }, IntPtr.Zero);
        return result;
    }
    public static string Title(IntPtr h) {
        var sb = new StringBuilder(512);
        GetWindowText(h, sb, sb.Capacity);
        return sb.ToString();
    }
}
"@

$exe = (Resolve-Path 'target\debug\iced-precheck.exe').Path
$out = Join-Path (Get-Location) 'evidence\logs\scroll-probe.stdout.txt'
$err = Join-Path (Get-Location) 'evidence\logs\scroll-probe.stderr.txt'
Remove-Item $out, $err -ErrorAction SilentlyContinue
$process = Start-Process -FilePath $exe -ArgumentList @('--page', 'virtual-list') -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
try {
    Start-Sleep -Seconds 3
    $windows = [Win32Scroll]::ForProcess([uint32]$process.Id)
    $target = $windows | Where-Object { [Win32Scroll]::IsWindowVisible($_) -and [Win32Scroll]::Title($_) -eq 'iced precheck' } | Select-Object -First 1
    if (-not $target) { Write-Output 'ERROR: window not found'; exit 3 }
    Write-Output "window=$target"

    # 先移动光标到窗口内，让 iced 的 cursor 状态有效；再按屏幕坐标投递 WM_MOUSEWHEEL。
    $rect = New-Object Win32Scroll+RECT
    [void][Win32Scroll]::GetWindowRect($target, [ref]$rect)
    $clientX = 260
    $clientY = 220
    $moveLParam = [IntPtr](($clientY -shl 16) -bor ($clientX -band 0xFFFF))
    [void][Win32Scroll]::PostMessageW($target, 0x0200, [IntPtr]0, $moveLParam)
    Start-Sleep -Milliseconds 300

    $screenX = $rect.Left + $clientX
    $screenY = $rect.Top + $clientY
    $wheelLParam = [IntPtr](($screenY -shl 16) -bor ($screenX -band 0xFFFF))
    for ($i = 0; $i -lt 6; $i++) {
        $delta = -120
        $wParam = [IntPtr](($delta -band 0xFFFF) -shl 16)
        [void][Win32Scroll]::PostMessageW($target, 0x020A, $wParam, $wheelLParam)
        Start-Sleep -Milliseconds 250
    }
    Start-Sleep -Seconds 2
} finally {
    if ($process -and -not $process.HasExited) { $process.Kill() }
    Start-Sleep -Milliseconds 300
    Write-Output '--- stdout ---'
    Get-Content $out -ErrorAction SilentlyContinue | Select-Object -Last 20
    Write-Output '--- stderr ---'
    Get-Content $err -ErrorAction SilentlyContinue | Select-Object -Last 10
}
