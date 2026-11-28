using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace S6.Probe;

/// <summary>
/// Spike S6: a minimal C# client of Andruna's Binder transport (ADR 0025),
/// the same wire as crates/andruna-binder/src/transport.rs and the
/// /dev/binder device in crates/andruna-binder-device: a message-mode
/// control pipe (32-byte messages), one shared-memory lane per thread with
/// a sequence/sleeping word pair and an auto-reset event per direction,
/// and a receive buffer section mapped by the broker and by this process.
/// The write stream is sent already packed (each transaction's data and
/// offsets inline, 8-byte aligned), which is what the device produces.
/// </summary>
public sealed unsafe class BinderClient : IDisposable
{
    // Control requests (transport::op).
    private const int OpHello = 1;
    private const int OpThread = 2;
    private const int OpMmap = 3;
    private const int OpMapped = 4;
    private const int OpContextMgr = 6;
    private const ulong ControlVersion = 1;

    // Lane layout (transport.rs).
    private const int LaneWrite = 64;
    private const int LaneWriteMax = (1 << 20) + (64 << 10);
    private const int LaneRead = LaneWrite + LaneWriteMax;
    private const int LaneReadMax = 64 << 10;
    private const int LaneSize = LaneRead + LaneReadMax;
    private const int ReqSeq = 40;
    private const int ReqWaiting = 44;
    private const int RespSeq = 48;
    private const int RespWaiting = 52;
    private const uint LaneFirstRead = 1;

    private readonly SafeFileHandle _pipe;
    private readonly nint _broker;
    private readonly nint _pollEvent;
    private readonly Lock _control = new();
    private readonly ThreadLocal<Lane> _lanes;
    private readonly List<Lane> _allLanes = [];
    private readonly TimeSpan _spin;
    private nint _buffer;

    private BinderClient(SafeFileHandle pipe, nint broker, nint pollEvent, TimeSpan spin)
    {
        _pipe = pipe;
        _broker = broker;
        _pollEvent = pollEvent;
        _spin = spin;
        _lanes = new ThreadLocal<Lane>(NewLane);
    }

    /// <summary>Connects to the broker on <paramref name="pipeName"/> and maps a receive buffer.</summary>
    public static BinderClient Connect(string pipeName, nuint bufferSize = (1 << 20) - 8192)
    {
        Native.WaitNamedPipeW(pipeName, 5000);
        var pipe = Native.CreateFileW(pipeName, Native.GenericRead | Native.GenericWrite, 0, 0, Native.OpenExisting,
            Native.SecuritySqosPresent | Native.SecurityIdentification, 0);
        if (pipe.IsInvalid)
        {
            throw new IOException($"cannot open {pipeName}: {Marshal.GetLastPInvokeError()}");
        }

        var mode = Native.PipeReadmodeMessage;
        if (!Native.SetNamedPipeHandleState(pipe, ref mode, 0, 0))
        {
            throw new IOException("SetNamedPipeHandleState failed");
        }

        var hello = Transact(pipe, new Msg { Op = OpHello, A = ControlVersion });
        var spinUs = Environment.GetEnvironmentVariable("ANDRUNA_BINDER_SPIN_US") is { } s && int.TryParse(s, out var us)
            ? us
            : Environment.ProcessorCount >= 4 ? 30 : 0;
        var c = new BinderClient(pipe, (nint)hello.A, (nint)hello.B, TimeSpan.FromMicroseconds(spinUs));
        c.Mmap(bufferSize);
        return c;
    }

    /// <summary>Makes this process the context manager (handle 0).</summary>
    public void BecomeContextManager(ulong binder = 0, ulong cookie = 0, uint flags = Uapi.FlatBinderFlagAcceptsFds) =>
        Call(new Msg { Op = OpContextMgr, Flags = flags, A = binder, B = cookie, C = 1 });

    /// <summary>
    /// One BINDER_WRITE_READ on this thread's lane: sends <paramref name="write"/>
    /// (packed), blocks until the broker has something to read when
    /// <paramref name="read"/> is not empty, and returns the bytes read.
    /// </summary>
    public int WriteRead(ReadOnlySpan<byte> write, Span<byte> read)
    {
        if (write.Length > LaneWriteMax)
        {
            throw new ArgumentException("write stream too large");
        }

        var lane = _lanes.Value!;
        var b = lane.View;
        var readCap = Math.Min(read.Length, LaneReadMax);
        var seen = Volatile.Read(ref *(int*)(b + RespSeq));
        write.CopyTo(new Span<byte>(b + LaneWrite, write.Length));
        *(ulong*)(b + 0) = (ulong)write.Length;
        *(ulong*)(b + 8) = (ulong)readCap;
        *(uint*)(b + 16) = LaneFirstRead;
        *(int*)(b + 20) = 0;
        *(ulong*)(b + 24) = 0;
        *(ulong*)(b + 32) = 0;
        if (!PostThenWait(lane, seen))
        {
            throw new IOException("the broker is gone");
        }

        var status = *(int*)(b + 20);
        var readLen = (int)Math.Min(*(ulong*)(b + 32), (ulong)readCap);
        new ReadOnlySpan<byte>(b + LaneRead, readLen).CopyTo(read);
        if (status < 0)
        {
            throw new IOException($"BINDER_WRITE_READ failed: errno {-status}");
        }

        return readLen;
    }

    public void Dispose()
    {
        foreach (var l in _allLanes)
        {
            Native.UnmapViewOfFile((nint)l.View);
            Native.CloseHandle(l.Section);
            Native.CloseHandle(l.Req);
            Native.CloseHandle(l.Resp);
        }

        if (_buffer != 0)
        {
            Native.UnmapViewOfFile(_buffer);
        }

        Native.CloseHandle(_broker);
        Native.CloseHandle(_pollEvent);
        _pipe.Dispose();
        _lanes.Dispose();
    }

    private bool PostThenWait(Lane lane, int seen)
    {
        var b = lane.View;
        ref var reqSeq = ref *(int*)(b + ReqSeq);
        ref var reqWaiting = ref *(int*)(b + ReqWaiting);
        ref var respSeq = ref *(int*)(b + RespSeq);
        ref var respWaiting = ref *(int*)(b + RespWaiting);
        var hot = Environment.TickCount64 - lane.LastMessageMs < 2;
        if (_spin > TimeSpan.Zero && hot)
        {
            Interlocked.Increment(ref reqSeq);
            if (Interlocked.Exchange(ref reqWaiting, 0) != 0)
            {
                Native.SetEvent(lane.Req);
            }

            var start = System.Diagnostics.Stopwatch.GetTimestamp();
            while (System.Diagnostics.Stopwatch.GetElapsedTime(start) < _spin)
            {
                for (var i = 0; i < 64; i++)
                {
                    if (Volatile.Read(ref respSeq) != seen)
                    {
                        lane.LastMessageMs = Environment.TickCount64;
                        return true;
                    }

                    Thread.SpinWait(1);
                }
            }
        }
        else
        {
            Volatile.Write(ref respWaiting, 1);
            Interlocked.Increment(ref reqSeq);
            if (Interlocked.Exchange(ref reqWaiting, 0) != 0)
            {
                Native.SignalObjectAndWait(lane.Req, lane.Resp, 2000, false);
            }
            else if (Volatile.Read(ref respSeq) == seen)
            {
                Native.WaitForSingleObject(lane.Resp, 2000);
            }
        }

        while (true)
        {
            Interlocked.Exchange(ref respWaiting, 1);
            if (Volatile.Read(ref respSeq) != seen)
            {
                lane.LastMessageMs = Environment.TickCount64;
                return true;
            }

            Native.WaitForSingleObject(lane.Resp, 2000);
            if (Volatile.Read(ref respSeq) != seen)
            {
                lane.LastMessageMs = Environment.TickCount64;
                return true;
            }

            if (Native.WaitForSingleObject(_broker, 0) == 0)
            {
                return false;
            }
        }
    }

    private void Mmap(nuint len)
    {
        var r = Call(new Msg { Op = OpMmap, A = len });
        var section = (nint)r.A;
        _buffer = Native.MapViewOfFile(section, Native.FileMapRead | Native.FileMapWrite, 0, 0, len);
        Native.CloseHandle(section);
        if (_buffer == 0)
        {
            throw new IOException("cannot map the receive buffer");
        }

        Call(new Msg { Op = OpMapped, A = (ulong)_buffer, B = len });
    }

    private Lane NewLane()
    {
        var r = Call(new Msg { Op = OpThread, A = (ulong)Native.GetCurrentThreadId() });
        var view = Native.MapViewOfFile((nint)r.A, Native.FileMapRead | Native.FileMapWrite, 0, 0, LaneSize);
        if (view == 0)
        {
            throw new IOException("cannot map a lane");
        }

        var lane = new Lane((byte*)view, (nint)r.A, (nint)r.B, (nint)r.C);
        lock (_control)
        {
            _allLanes.Add(lane);
        }

        return lane;
    }

    private Msg Call(Msg m)
    {
        lock (_control)
        {
            var r = Transact(_pipe, m);
            if (r.Op < 0)
            {
                throw new IOException($"control request {m.Op} failed: errno {-r.Op}");
            }

            return r;
        }
    }

    private static Msg Transact(SafeFileHandle pipe, Msg m)
    {
        Span<byte> reply = stackalloc byte[64];
        var req = m.ToBytes();
        fixed (byte* rq = req)
        fixed (byte* rp = reply)
        {
            if (!Native.TransactNamedPipe(pipe, rq, (uint)req.Length, rp, (uint)reply.Length, out var n, 0) || n != 32)
            {
                throw new IOException($"control pipe failed: {Marshal.GetLastPInvokeError()}");
            }

            return Msg.FromBytes(reply[..32]);
        }
    }

    private sealed class Lane(byte* view, nint section, nint req, nint resp)
    {
        public byte* View { get; } = view;

        public nint Section { get; } = section;

        public nint Req { get; } = req;

        public nint Resp { get; } = resp;

        public long LastMessageMs { get; set; } = long.MinValue / 2;
    }

    private struct Msg
    {
        public int Op;
        public uint Flags;
        public ulong A;
        public ulong B;
        public ulong C;

        public readonly byte[] ToBytes()
        {
            var b = new byte[32];
            BitConverter.TryWriteBytes(b.AsSpan(0), Op);
            BitConverter.TryWriteBytes(b.AsSpan(4), Flags);
            BitConverter.TryWriteBytes(b.AsSpan(8), A);
            BitConverter.TryWriteBytes(b.AsSpan(16), B);
            BitConverter.TryWriteBytes(b.AsSpan(24), C);
            return b;
        }

        public static Msg FromBytes(ReadOnlySpan<byte> b) => new()
        {
            Op = BitConverter.ToInt32(b),
            Flags = BitConverter.ToUInt32(b[4..]),
            A = BitConverter.ToUInt64(b[8..]),
            B = BitConverter.ToUInt64(b[16..]),
            C = BitConverter.ToUInt64(b[24..]),
        };
    }
}

/// <summary>The binder UAPI subset the spike needs (linux/android/binder.h, protocol 8).</summary>
public static class Uapi
{
    public const int TransactionDataSize = 64;
    public const uint FlatBinderFlagAcceptsFds = 0x100;
    public const uint TfOneWay = 0x01;

    private static uint Ioc(uint dir, char ty, uint nr, int size) => (dir << 30) | ((uint)ty << 8) | nr | ((uint)size << 16);

    public static readonly uint BcTransaction = Ioc(1, 'c', 0, TransactionDataSize);
    public static readonly uint BcReply = Ioc(1, 'c', 1, TransactionDataSize);
    public static readonly uint BcFreeBuffer = Ioc(1, 'c', 3, 8);
    public static readonly uint BcIncrefsDone = Ioc(1, 'c', 8, 16);
    public static readonly uint BcAcquireDone = Ioc(1, 'c', 9, 16);
    public static readonly uint BcEnterLooper = Ioc(0, 'c', 12, 0);

    public static readonly uint BrTransaction = Ioc(2, 'r', 2, TransactionDataSize);
    public static readonly uint BrReply = Ioc(2, 'r', 3, TransactionDataSize);
    public static readonly uint BrDeadReply = Ioc(0, 'r', 5, 0);
    public static readonly uint BrIncrefs = Ioc(2, 'r', 7, 16);
    public static readonly uint BrAcquire = Ioc(2, 'r', 8, 16);
    public static readonly uint BrFailedReply = Ioc(0, 'r', 17, 0);

    public static int SizeOf(uint cmd) => (int)((cmd >> 16) & 0x3FFF);
}

/// <summary>A received transaction: where its data is in the receive buffer, and who sent it (from the broker).</summary>
public readonly record struct Transaction(uint Code, uint Flags, int SenderPid, uint SenderEuid, ulong Buffer, int DataSize)
{
    public unsafe ReadOnlySpan<byte> Data => new((void*)Buffer, DataSize);
}

/// <summary>Builds packed write streams.</summary>
public sealed class StreamWriter
{
    private readonly MemoryStream _s = new();

    public int Length => (int)_s.Length;

    public void Clear() => _s.SetLength(0);

    public ReadOnlySpan<byte> Bytes => _s.GetBuffer().AsSpan(0, (int)_s.Length);

    public void U32(uint v) => _s.Write(BitConverter.GetBytes(v));

    public void U64(ulong v) => _s.Write(BitConverter.GetBytes(v));

    /// <summary>BC_TRANSACTION or BC_REPLY with data inline (no objects).</summary>
    public void Transaction(uint cmd, uint handle, uint code, uint flags, ReadOnlySpan<byte> data)
    {
        U32(cmd);
        U64(handle);
        U64(0);
        U32(code);
        U32(flags);
        U32(0);
        U32(0);
        U64((ulong)data.Length);
        U64(0);
        U64(0);
        U64(0);
        _s.Write(data);
        var pad = (8 - (data.Length % 8)) % 8;
        for (var i = 0; i < pad; i++)
        {
            _s.WriteByte(0);
        }
    }
}

/// <summary>Reads a BR_* stream.</summary>
public static class StreamReader
{
    public static IEnumerable<(uint Cmd, Transaction? Tr, ulong Arg0, ulong Arg1)> Parse(byte[] r, int len)
    {
        var pos = 0;
        while (pos + 4 <= len)
        {
            var cmd = BitConverter.ToUInt32(r, pos);
            var a = pos + 4;
            pos = a + Uapi.SizeOf(cmd);
            Transaction? tr = null;
            if (cmd == Uapi.BrTransaction || cmd == Uapi.BrReply)
            {
                tr = new Transaction(
                    BitConverter.ToUInt32(r, a + 16),
                    BitConverter.ToUInt32(r, a + 20),
                    BitConverter.ToInt32(r, a + 24),
                    BitConverter.ToUInt32(r, a + 28),
                    BitConverter.ToUInt64(r, a + 48),
                    (int)BitConverter.ToUInt64(r, a + 32));
            }

            var size = Uapi.SizeOf(cmd);
            yield return (cmd, tr, size >= 8 ? BitConverter.ToUInt64(r, a) : 0, size >= 16 ? BitConverter.ToUInt64(r, a + 8) : 0);
        }
    }
}

internal static unsafe partial class Native
{
    public const uint GenericRead = 0x80000000;
    public const uint GenericWrite = 0x40000000;
    public const uint OpenExisting = 3;
    public const uint SecuritySqosPresent = 0x00100000;
    public const uint SecurityIdentification = 0x00010000;
    public const uint PipeReadmodeMessage = 2;
    public const uint FileMapWrite = 2;
    public const uint FileMapRead = 4;

    [LibraryImport("kernel32.dll", EntryPoint = "CreateFileW", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    public static partial SafeFileHandle CreateFileW(string name, uint access, uint share, nint security, uint disposition, uint flags, nint template);

    [LibraryImport("kernel32.dll", EntryPoint = "WaitNamedPipeW", StringMarshalling = StringMarshalling.Utf16)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool WaitNamedPipeW(string name, uint timeout);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool SetNamedPipeHandleState(SafeFileHandle pipe, ref uint mode, nint maxCollection, nint timeout);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool TransactNamedPipe(SafeFileHandle pipe, byte* inBuf, uint inLen, byte* outBuf, uint outLen, out uint read, nint overlapped);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    public static partial nint MapViewOfFile(nint section, uint access, uint offHigh, uint offLow, nuint size);

    [LibraryImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool UnmapViewOfFile(nint view);

    [LibraryImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool CloseHandle(nint h);

    [LibraryImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool SetEvent(nint h);

    [LibraryImport("kernel32.dll")]
    public static partial uint WaitForSingleObject(nint h, uint ms);

    [LibraryImport("kernel32.dll")]
    public static partial uint SignalObjectAndWait(nint signal, nint wait, uint ms, [MarshalAs(UnmanagedType.Bool)] bool alertable);

    [LibraryImport("kernel32.dll")]
    public static partial uint GetCurrentThreadId();
}
