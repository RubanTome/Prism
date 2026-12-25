# Chooses a file in the "Open" window of Prism, without the mouse or the keyboard.
param([string]$File)
Add-Type @"
using System; using System.Runtime.InteropServices;
public class Dialog {
    [DllImport("user32.dll")] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string type, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr window, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr window, int message, IntPtr w, string l);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, int message, IntPtr w, IntPtr l);
    public static IntPtr Of(int wanted) {
        for (IntPtr w = IntPtr.Zero; (w = FindWindowEx(IntPtr.Zero, w, "#32770", null)) != IntPtr.Zero; ) {
            int process; GetWindowThreadProcessId(w, out process);
            if (process == wanted && IsWindowVisible(w)) return w;
        }
        return IntPtr.Zero;
    }
}
"@
foreach ($i in 1..40) {
    foreach ($prism in Get-Process prism* ) {
        $window = [Dialog]::Of($prism.Id)
        if ($window -eq [IntPtr]::Zero) { continue }
        Start-Sleep 1
        $name = [Dialog]::GetDlgItem($window, 1148)
        [void][Dialog]::SendMessage($name, 0x000C, [IntPtr]::Zero, $File) # WM_SETTEXT
        [void][Dialog]::PostMessage([Dialog]::GetDlgItem($window, 1), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) # BM_CLICK
        Write-Host "answered the window of $($prism.Name)"
        exit 0
    }
    Start-Sleep -Milliseconds 500
}
throw "Prism opened no window to choose a file"
