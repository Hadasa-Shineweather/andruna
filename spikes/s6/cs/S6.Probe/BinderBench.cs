using System.Diagnostics;

namespace S6.Probe;

/// <summary>
/// The two Binder roles of the spike. The broker and the Rust peer are in
/// spikes/s6/binder-peer, which starts this program with
/// ANDRUNA_BINDER_PIPE set and its process id allowed in the broker.
/// </summary>
internal static class BinderBench
{
    private const uint CodeEcho = 1;
    private const uint CodeIdentity = 3;
    private const uint CodeExit = 99;

    /// <summary>Context manager: echoes every call; code 3 answers the caller's pid and uid as the broker reports them.</summary>
    public static int Serve()
    {
        using var c = BinderClient.Connect(Pipe());
        c.BecomeContextManager();
        var w = new StreamWriter();
        w.U32(Uapi.BcEnterLooper);
        var read = new byte[64 << 10];
        while (true)
        {
            var n = c.WriteRead(w.Bytes, read);
            w.Clear();
            foreach (var (cmd, tr, a0, a1) in StreamReader.Parse(read, n))
            {
                if (cmd == Uapi.BrIncrefs || cmd == Uapi.BrAcquire)
                {
                    w.U32(cmd == Uapi.BrIncrefs ? Uapi.BcIncrefsDone : Uapi.BcAcquireDone);
                    w.U64(a0);
                    w.U64(a1);
                    continue;
                }

                if (cmd != Uapi.BrTransaction || tr is not { } t)
                {
                    continue;
                }

                byte[] reply = t.Code switch
                {
                    CodeIdentity => [.. BitConverter.GetBytes(t.SenderPid), .. BitConverter.GetBytes(t.SenderEuid)],
                    _ => t.Data.ToArray(),
                };
                w.U32(Uapi.BcFreeBuffer);
                w.U64(t.Buffer);
                if (t.Code == CodeExit)
                {
                    return 0;
                }

                if ((t.Flags & Uapi.TfOneWay) == 0)
                {
                    w.Transaction(Uapi.BcReply, 0, 0, 0, reply);
                }
            }
        }
    }

    /// <summary>Client: checks the identity the context manager sees, then times round trips.</summary>
    public static int Call(int iters)
    {
        using var c = BinderClient.Connect(Pipe());
        var read = new byte[64 << 10];
        var w = new StreamWriter();
        var id = CallOnce(c, w, read, CodeIdentity, []);
        Console.WriteLine($"IDENTITY pid={BitConverter.ToInt32(id)} uid={BitConverter.ToUInt32(id, 4)} self={Environment.ProcessId}");
        foreach (var size in new[] { 100, 4096 })
        {
            var payload = new byte[size];
            Array.Fill(payload, (byte)0x5a);
            for (var i = 0; i < 500; i++)
            {
                CallOnce(c, w, read, CodeEcho, payload);
            }

            var t = new double[iters];
            for (var i = 0; i < iters; i++)
            {
                var s = Stopwatch.GetTimestamp();
                var r = CallOnce(c, w, read, CodeEcho, payload);
                t[i] = Stopwatch.GetElapsedTime(s).TotalMicroseconds;
                if (r.Length != size)
                {
                    throw new InvalidOperationException("short echo");
                }
            }

            Array.Sort(t);
            Console.WriteLine($"ROUNDTRIP bytes={size} iters={iters} p50_us={t[iters / 2]:F1} p99_us={t[(int)(iters * 0.99)]:F1}");
        }

        w.Clear();
        w.Transaction(Uapi.BcTransaction, 0, CodeExit, Uapi.TfOneWay, []);
        c.WriteRead(w.Bytes, []);
        return 0;
    }

    private static byte[] CallOnce(BinderClient c, StreamWriter w, byte[] read, uint code, byte[] data)
    {
        w.Clear();
        w.Transaction(Uapi.BcTransaction, 0, code, 0, data);
        var first = true;
        while (true)
        {
            var n = c.WriteRead(first ? w.Bytes : [], read);
            first = false;
            foreach (var (cmd, tr, _, _) in StreamReader.Parse(read, n))
            {
                if (cmd == Uapi.BrDeadReply || cmd == Uapi.BrFailedReply)
                {
                    throw new InvalidOperationException($"call failed: {cmd:x}");
                }

                if (cmd == Uapi.BrReply && tr is { } t)
                {
                    var v = t.Data.ToArray();
                    w.Clear();
                    w.U32(Uapi.BcFreeBuffer);
                    w.U64(t.Buffer);
                    c.WriteRead(w.Bytes, []);
                    return v;
                }
            }
        }
    }

    private static string Pipe() => Environment.GetEnvironmentVariable("ANDRUNA_BINDER_PIPE")
        ?? throw new InvalidOperationException("ANDRUNA_BINDER_PIPE is not set");
}
