# Runs a command line on a separate, invisible desktop and waits for it, so that
# tests with windows do not disturb whoever is using the computer. Its output
# has to go to a file. There is no keyboard, focus or Explorer there, so the
# tests of the keyboard and of the bar need the real desktop.
# Usage: powershell -File scripts/run-apart.ps1 "cmd.exe /c cargo test > out.log 2>&1"
param([string]$Line, [int]$Seconds = 120)
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Apart {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct SI { public int cb; public string r; public string desktop; public string title; public int x,y,xs,ys,xc,yc,fill,flags; public short show, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] public struct PI { public IntPtr process, thread; public int pid, tid; }
  [DllImport("user32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateDesktopW(string n, IntPtr a, IntPtr b, int f, uint access, ref SA s);
  [StructLayout(LayoutKind.Sequential)] struct SA { public int n; public IntPtr d; public int i; }
  [DllImport("advapi32", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool ConvertStringSecurityDescriptorToSecurityDescriptorW(string s, int v, out IntPtr d, IntPtr z);
  [DllImport("user32")] static extern bool CloseDesktop(IntPtr d);
  [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool CreateProcessW(string a, System.Text.StringBuilder c, IntPtr p, IntPtr t, bool inh, uint flags, IntPtr env, string dir, ref SI si, out PI pi);
  [DllImport("kernel32")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32")] static extern bool GetExitCodeProcess(IntPtr h, out int c);
  [DllImport("kernel32")] static extern bool TerminateProcess(IntPtr h, int c);
  public static int Run(string line, int seconds) {
    string name = "rheo-apart-" + System.Diagnostics.Process.GetCurrentProcess().Id;
    var sid = System.Security.Principal.WindowsIdentity.GetCurrent().User.Value;
    var sa = new SA(); sa.n = Marshal.SizeOf(typeof(SA));
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW("D:(A;;GA;;;" + sid + ")S:(ML;;NW;;;LW)", 1, out sa.d, IntPtr.Zero)) throw new System.ComponentModel.Win32Exception();
    IntPtr d = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, ref sa);
    if (d == IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
    var si = new SI(); si.cb = Marshal.SizeOf(typeof(SI)); si.desktop = "winsta0\\" + name; PI pi;
    if (!CreateProcessW(null, new System.Text.StringBuilder(line), IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, null, ref si, out pi)) throw new System.ComponentModel.Win32Exception();
    int code = -1;
    if (WaitForSingleObject(pi.process, (uint)seconds * 1000) == 0) GetExitCodeProcess(pi.process, out code); else TerminateProcess(pi.process, 99);
    CloseDesktop(d); return code;
  }
}
'@
"exit code: " + [Apart]::Run($Line, $Seconds)
