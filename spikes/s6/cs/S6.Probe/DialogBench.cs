using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using Andruna.Manager.Core.Sysd;

namespace S6.Probe;

/// <summary>
/// Request-to-visible time of the permission dialog: the RequestDialog test
/// trigger to a sysd started with --test-dialogs, while this process polls
/// for the manager's dialog window (visible and not cloaked). The dialog is
/// then closed with WM_CLOSE (answered "dismissed"). sysd's own number
/// (request to the manager's first-frame report) comes back in the result.
///
/// warm: the manager runs in the background (started once by this tool).
/// cold: no manager runs; sysd starts it (ANDRUNA_MANAGER_EXE set for sysd).
/// </summary>
internal static partial class DialogBench
{
    private static readonly string[] Titles = ["Permission request", "בקשת הרשאה"];

    public static async Task<int> Run(string instance, int iterations, string mode, string managerExe)
    {
        var pipe = SysdEndpoint.PipeNameForCurrentUser(instance);
        if (mode == "warm")
        {
            KillManagers();
            var info = new ProcessStartInfo(managerExe, "--background") { UseShellExecute = false };
            info.Environment["ANDRUNA_MANAGER_INSTANCE"] = instance;
            Process.Start(info)!.Dispose();
            await Task.Delay(4000);
        }

        for (var i = 0; i < iterations; i++)
        {
            if (mode == "cold")
            {
                KillManagers();
                await Task.Delay(1500);
            }

            using var client = new SysdClient(pipe, callTimeout: TimeSpan.FromSeconds(40));
            await client.PingAsync();
            var start = Stopwatch.GetTimestamp();
            var request = client.RequestDialogAsync(
                "com.example.camera",
                new DialogBody.Permission("android.permission-group.CAMERA", ["android.permission.CAMERA"], true),
                30_000);
            double visibleMs = -1;
            nint hwnd = 0;
            while (!request.IsCompleted && Stopwatch.GetElapsedTime(start) < TimeSpan.FromSeconds(30))
            {
                hwnd = FindDialog();
                if (hwnd != 0)
                {
                    visibleMs = Stopwatch.GetElapsedTime(start).TotalMilliseconds;
                    break;
                }

                Thread.Sleep(0);
            }

            await Task.Delay(400);
            if (hwnd != 0)
            {
                PostMessageW(hwnd, 0x0010, 0, 0);
            }

            var r = await request;
            Console.WriteLine(r.IsOk
                ? $"DIALOG mode={mode} i={i} visible_ms={visibleMs:F1} sysd_shown_ms={r.Value!.ShownUs / 1000.0:F1} choice={r.Value.Choice}"
                : $"DIALOG mode={mode} i={i} failed={r.Outcome} {r.Detail}");
            await Task.Delay(600);
        }

        if (mode == "warm")
        {
            KillManagers();
        }

        return 0;
    }

    private static void KillManagers()
    {
        foreach (var p in Process.GetProcessesByName("Andruna.Manager"))
        {
            p.Kill();
            p.WaitForExit(5000);
            p.Dispose();
        }
    }

    private static nint FindDialog()
    {
        nint found = 0;
        var managers = Process.GetProcessesByName("Andruna.Manager").Select(p => (uint)p.Id).ToHashSet();
        EnumWindows((h, _) =>
        {
            GetWindowThreadProcessId(h, out var pid);
            if (!managers.Contains(pid) || !IsWindowVisible(h))
            {
                return true;
            }

            var sb = new StringBuilder(128);
            GetWindowTextW(h, sb, sb.Capacity);
            if (!Titles.Contains(sb.ToString()))
            {
                return true;
            }

            if (DwmGetWindowAttribute(h, 14, out var cloaked, 4) == 0 && cloaked != 0)
            {
                return true;
            }

            found = h;
            return false;
        }, 0);
        return found;
    }

    private delegate bool EnumProc(nint hwnd, nint lparam);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumProc proc, nint lparam);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(nint hwnd, out uint pid);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(nint hwnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowTextW(nint hwnd, StringBuilder text, int max);

    [DllImport("user32.dll")]
    private static extern bool PostMessageW(nint hwnd, uint msg, nint w, nint l);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(nint hwnd, int attr, out int value, int size);
}
