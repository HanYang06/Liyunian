# Arena UIA 冒烟：启动真实 iced arena 窗口，枚举 Windows UI Automation 树。
# 运行：pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/arena-uia.ps1
# 预期（与预检结论一致）：iced 0.14 没有无障碍语义，UIA 根下 0 个子节点。

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Win32ArenaWindows {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int count);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder text, int count);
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
    public static string ClassName(IntPtr h) {
        var sb = new StringBuilder(256);
        GetClassName(h, sb, sb.Capacity);
        return sb.ToString();
    }
}
"@

$exe = (Resolve-Path 'target\debug\arena.exe').Path
$out = Join-Path (Get-Location) 'evidence\arena\logs\uia-tree.txt'
$stdout = Join-Path (Get-Location) 'evidence\arena\logs\arena-uia.stdout.txt'
$stderr = Join-Path (Get-Location) 'evidence\arena\logs\arena-uia.stderr.txt'
Remove-Item $stdout, $stderr -ErrorAction SilentlyContinue
$process = Start-Process -FilePath $exe -ArgumentList @('--mode', 'uia', '--scene', 'modal', '--seconds', '25') -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
$lines = New-Object System.Collections.Generic.List[string]
try {
    Start-Sleep -Seconds 4
    $windows = [Win32ArenaWindows]::ForProcess([uint32]$process.Id)
    $lines.Add("pid=" + $process.Id + " top_level_windows=" + $windows.Count)
    foreach ($h in $windows) {
        $lines.Add("window hwnd=" + $h + " visible=" + ([Win32ArenaWindows]::IsWindowVisible($h)) + " title=[" + ([Win32ArenaWindows]::Title($h)) + "] class=[" + ([Win32ArenaWindows]::ClassName($h)) + "]")
    }
    $visible = $windows | Where-Object { [Win32ArenaWindows]::IsWindowVisible($_) -and [Win32ArenaWindows]::Title($_) -eq 'iced arena' }
    $lines.Add("visible_arena_windows=" + $visible.Count)
    foreach ($h in $visible) {
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($h)
        $lines.Add("root.control_type=" + $root.Current.ControlType.ProgrammaticName + " root.name=[" + $root.Current.Name + "] root.class=[" + $root.Current.ClassName + "]")
        $descendants = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $lines.Add("descendant_count=" + $descendants.Count)
        for ($i = 0; $i -lt $descendants.Count; $i++) {
            $element = $descendants.Item($i)
            $lines.Add("  [" + $i + "] type=" + $element.Current.ControlType.ProgrammaticName + " name=[" + $element.Current.Name + "] class=[" + $element.Current.ClassName + "]")
        }
        foreach ($kind in @('Button', 'Edit', 'Text')) {
            $condition = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::$kind)
            $found = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition)
            $lines.Add("ControlType." + $kind + " count=" + $found.Count)
        }
        $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
        $child = $walker.GetFirstChild($root)
        $lines.Add("control_view_first_child=" + ($null -ne $child))
    }
} finally {
    if ($process -and -not $process.HasExited) { $process.Kill() }
    $lines | Set-Content -Path $out -Encoding UTF8
    $lines | ForEach-Object { Write-Output $_ }
    Write-Output '--- app stdout ---'
    Get-Content $stdout -ErrorAction SilentlyContinue | Select-Object -First 4
}
