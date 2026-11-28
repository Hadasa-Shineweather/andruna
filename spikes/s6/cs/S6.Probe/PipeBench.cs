using System.Diagnostics;
using Andruna.Manager.Core.Sysd;

namespace S6.Probe;

/// <summary>Round trips of the sysd pipe protocol through the manager's production client (SysdClient).</summary>
internal static class PipeBench
{
    public static async Task<int> Ping(string pipe, int iters)
    {
        using var client = new SysdClient(SysdEndpoint.PipeNameForCurrentUser(pipe));
        var first = Stopwatch.GetTimestamp();
        var r = await client.PingAsync();
        Console.WriteLine($"CONNECT_AND_FIRST_PING ms={Stopwatch.GetElapsedTime(first).TotalMilliseconds:F2} ok={r.IsOk} outcome={r.Outcome} pipe={pipe}");
        if (!r.IsOk)
        {
            return 1;
        }

        for (var i = 0; i < 500; i++)
        {
            await client.PingAsync();
        }

        var t = new double[iters];
        for (var i = 0; i < iters; i++)
        {
            var s = Stopwatch.GetTimestamp();
            await client.PingAsync();
            t[i] = Stopwatch.GetElapsedTime(s).TotalMicroseconds;
        }

        Array.Sort(t);
        Console.WriteLine($"PIPE_PING iters={iters} p50_us={t[iters / 2]:F1} p99_us={t[(int)(iters * 0.99)]:F1}");
        return 0;
    }
}
