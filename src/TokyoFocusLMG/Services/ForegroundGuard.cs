using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;

namespace TokyoFocusLMG.Services;

public sealed record ForegroundApp(string ProcessName, string WindowTitle);
public sealed record RunningApp(string ProcessName, string WindowTitle);

public static class ForegroundGuard
{
    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int count);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hWnd);

    public static ForegroundApp? GetForegroundApp()
    {
        var handle = GetForegroundWindow();
        if (handle == IntPtr.Zero)
        {
            return null;
        }

        GetWindowThreadProcessId(handle, out var processId);
        if (processId == 0)
        {
            return null;
        }

        try
        {
            using var process = Process.GetProcessById((int)processId);
            var titleBuilder = new StringBuilder(512);
            GetWindowText(handle, titleBuilder, titleBuilder.Capacity);
            return new ForegroundApp(NormalizeProcessName(process.ProcessName), titleBuilder.ToString());
        }
        catch
        {
            return null;
        }
    }

    public static IReadOnlyList<RunningApp> GetWindowedApps()
    {
        var apps = new List<RunningApp>();
        foreach (var process in Process.GetProcesses())
        {
            try
            {
                if (process.MainWindowHandle == IntPtr.Zero || !IsWindowVisible(process.MainWindowHandle))
                {
                    continue;
                }

                var title = process.MainWindowTitle?.Trim() ?? string.Empty;
                apps.Add(new RunningApp(NormalizeProcessName(process.ProcessName), title));
            }
            catch
            {
                // A process can exit while the list is being built.
            }
            finally
            {
                process.Dispose();
            }
        }

        return apps
            .GroupBy(app => app.ProcessName, StringComparer.OrdinalIgnoreCase)
            .Select(group => group.First() with { WindowTitle = group.First().WindowTitle })
            .OrderBy(app => app.ProcessName, StringComparer.OrdinalIgnoreCase)
            .ToList();
    }

    public static string NormalizeProcessName(string value)
    {
        var name = (value ?? string.Empty).Trim();
        if (name.Length == 0)
        {
            return string.Empty;
        }

        return name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
            ? name
            : name + ".exe";
    }
}
