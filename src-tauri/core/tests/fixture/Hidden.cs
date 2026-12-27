// Runs a program on a desktop of its own that nobody sees, so tests can open and work windows beside the owner.
// Hidden.exe <file for the output> <program> [arguments]
using System; using System.Runtime.InteropServices; using System.Text;
static class Hidden {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct STARTUPINFO { public int cb; public string r1, desktop, title; public int x, y, xs, ys, xc, yc, fill, flags; public short show, r2; public IntPtr r3, stdin, stdout, stderr; }
  [StructLayout(LayoutKind.Sequential)] struct PROCESS { public IntPtr process, thread; public int pid, tid; }
  [StructLayout(LayoutKind.Sequential)] struct SECURITY { public int size; public IntPtr descriptor; public bool inherit; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateProcess(string app, StringBuilder line, IntPtr a, IntPtr b, bool inherit, uint flags, IntPtr env, string dir, ref STARTUPINFO start, out PROCESS made);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateFile(string name, uint access, uint share, ref SECURITY security, uint how, uint flags, IntPtr template);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out int code);
  static int Main(string[] a) {
    string name = "jarvis-test-" + System.Diagnostics.Process.GetCurrentProcess().Id;
    if (CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x1FF, IntPtr.Zero) == IntPtr.Zero) { Console.Error.WriteLine("no desktop: " + Marshal.GetLastWin32Error()); return 90; }
    var share = new SECURITY { size = Marshal.SizeOf(typeof(SECURITY)), inherit = true };
    IntPtr file = CreateFile(a[0], 0x40000000, 3, ref share, 2, 0x80, IntPtr.Zero);
    var s = new STARTUPINFO { desktop = name, flags = 0x100, stdout = file, stderr = file }; s.cb = Marshal.SizeOf(typeof(STARTUPINFO));
    var line = new StringBuilder(); for (int i = 1; i < a.Length; i++) line.Append(i > 1 ? " " : "").Append('"').Append(a[i]).Append('"');
    PROCESS p; if (!CreateProcess(null, line, IntPtr.Zero, IntPtr.Zero, true, 0x08000000, IntPtr.Zero, null, ref s, out p)) { Console.Error.WriteLine("no process: " + Marshal.GetLastWin32Error()); return 91; }
    WaitForSingleObject(p.process, 0xFFFFFFFF); int code; GetExitCodeProcess(p.process, out code); return code;
  }
}
