using System.Runtime.CompilerServices;
using Andruna.Manager.Core.Dialogs;
using Andruna.Manager.Core.Events;
using Andruna.Manager.Core.Sysd;

namespace Andruna.Manager.Tests;

/// <summary>The manager's codec for the system dialog messages (golden file <c>v1-dialogs.txt</c>, written by the Rust encoder).</summary>
public class DialogGoldenTests
{
    private static string Fixture([CallerFilePath] string here = "") => Path.GetFullPath(Path.Combine(
        Path.GetDirectoryName(here)!, "..", "..", "..", "crates", "andruna-ipc", "tests", "golden", "v1-dialogs.txt"));

    private static readonly Dictionary<string, (uint Id, byte[] Payload)> Golden = File.ReadAllLines(Fixture())
        .Where(l => l.Length > 0 && !l.StartsWith('#'))
        .Select(l => l.Split(' '))
        .ToDictionary(f => f[0], f => (uint.Parse(f[1]), Convert.FromHexString(f[2])));

    private static readonly DialogBody Camera = new DialogBody.Permission("android.permission-group.CAMERA", ["android.permission.CAMERA"], true);

    public static TheoryData<string, SysdRequest> Requests => new()
    {
        { "request.wait_dialog", SysdRequest.WaitDialog("he-IL", 25_000) },
        { "request.dialog_shown", SysdRequest.DialogShown(0x0102030405060708) },
        { "request.finish_dialog", SysdRequest.FinishDialog(5, DialogChoice.AllowOnce) },
        { "request.request_dialog_permission", SysdRequest.RequestDialog("com.example.camera", Camera, 60_000) },
        { "request.request_dialog_crash", SysdRequest.RequestDialog("com.example.app", new DialogBody.Crash(4242, 0xC0000005, "java.lang.IllegalStateException: boom"), 1000) },
    };

    public static TheoryData<string, SysdResponse> Responses => new()
    {
        {
            "response.dialogs_permission", new SysdResponse.Dialogs(new DialogBatch([3, 4], new SysdDialog(
                5, "com.example.camera", "מצלמה", @"C:\Andruna\app\com.example.camera\icon.png",
                new DialogBody.Permission("android.permission-group.CONTACTS", ["android.permission.READ_CONTACTS", "android.permission.WRITE_CONTACTS"], false))))
        },
        { "response.dialogs_crash", new SysdResponse.Dialogs(new DialogBatch([], new SysdDialog(6, "com.example.app", "Example", string.Empty, new DialogBody.Crash(4242, 1, string.Empty)))) },
        { "response.dialogs_empty", new SysdResponse.Dialogs(new DialogBatch([], null)) },
        { "response.dialog_shown_noted", new SysdResponse.DialogShownNoted() },
        { "response.dialog_finished", new SysdResponse.DialogFinished() },
        { "response.dialog_result", new SysdResponse.DialogResult(new DialogOutcome(DialogChoice.Deny, 41_250)) },
        { "response.error_no_dialog_host", new SysdResponse.Error(SysdErrorCode.NoDialogHost, "no manager") },
        { "response.error_unknown_dialog", new SysdResponse.Error(SysdErrorCode.UnknownDialog, "x") },
        { "response.error_invalid_choice", new SysdResponse.Error(SysdErrorCode.InvalidChoice, "x") },
        { "response.error_dialog_timed_out", new SysdResponse.Error(SysdErrorCode.DialogTimedOut, "x") },
    };

    [Fact]
    public void Fixture_CoversEveryMessage()
    {
        var names = Requests.Select(r => (string)r[0]).Concat(Responses.Select(r => (string)r[0]));
        Assert.Equal(Golden.Keys.Order(), names.Order());
    }

    [Theory]
    [MemberData(nameof(Requests))]
    public void Requests_EncodeToTheGoldenBytes(string name, SysdRequest request)
    {
        var (id, payload) = Golden[name];
        Assert.Equal(Convert.ToHexString(payload), Convert.ToHexString(SysdWire.EncodeRequest(request, id)));

        // The test server decodes what the client sends.
        var (gotId, decoded) = TestWire.DecodeRequest(payload);
        Assert.Equal(id, gotId);
        Assert.Equal(request.Kind, decoded.Kind);
        Assert.Equal(request.Dialog, decoded.Dialog);
    }

    [Theory]
    [MemberData(nameof(Responses))]
    public void Responses_DecodeFromTheGoldenBytes(string name, SysdResponse expected)
    {
        var (id, payload) = Golden[name];
        var (gotId, response) = SysdWire.DecodeResponse(payload);
        Assert.Equal(id, gotId);
        Assert.Equal(expected, response);
        Assert.Equal(Convert.ToHexString(payload), Convert.ToHexString(TestWire.Encode(expected, id)));
    }

    [Fact]
    public void Decoder_RejectsEveryTruncation_AndTrailingBytes()
    {
        foreach (var (_, payload) in Golden.Where(g => g.Key.StartsWith("response.")).Select(g => g.Value))
        {
            for (var cut = 0; cut < payload.Length; cut++)
            {
                Assert.Throws<SysdProtocolException>(() => SysdWire.DecodeResponse(payload.AsSpan(0, cut)));
            }

            Assert.Throws<SysdProtocolException>(() => SysdWire.DecodeResponse([.. payload, 0]));
        }
    }

    [Fact]
    public void UnknownDialogTypes_AreSkipped()
    {
        var payload = TestWire.Encode(new SysdResponse.Dialogs(new DialogBatch([], new SysdDialog(1, "a.b", "A", string.Empty, new DialogBody.Unknown(77)))), 3);
        var (_, r) = SysdWire.DecodeResponse(payload);
        Assert.Equal(new DialogBody.Unknown(77), ((SysdResponse.Dialogs)r).Value.Dialog!.Body);
    }
}

internal sealed class RecordingDialogs : IDialogPresenter
{
    public List<(DialogSession Session, PermissionPrompt Prompt)> Permissions { get; } = [];

    public List<(DialogSession Session, CrashReport Report)> Crashes { get; } = [];

    public List<ulong> Closed { get; } = [];

    public void ShowPermission(DialogSession session, PermissionPrompt prompt)
    {
        lock (this)
        {
            Permissions.Add((session, prompt));
        }
    }

    public void ShowCrash(DialogSession session, CrashReport report)
    {
        lock (this)
        {
            Crashes.Add((session, report));
        }
    }

    public void Close(ulong id)
    {
        lock (this)
        {
            Closed.Add(id);
        }
    }
}

public class DialogPumpTests
{
    private static readonly KeyStrings Strings = new();

    private static readonly DialogBody Camera = new DialogBody.Permission("android.permission-group.CAMERA", ["android.permission.CAMERA"], true);

    private static async Task Until(Func<bool> condition)
    {
        var start = DateTime.UtcNow;
        while (!condition())
        {
            Assert.True(DateTime.UtcNow - start < TimeSpan.FromSeconds(10), "timed out");
            await Task.Delay(10);
        }
    }

    /// <summary>
    /// A fake sysd with one queued permission dialog, a crash dialog and a
    /// cancellation: the pump shows them, reports the first frame and the
    /// choice on its second connection, and closes the cancelled one.
    /// </summary>
    [Fact]
    public async Task ShowsDialogs_ReportsShownAndChoice_ClosesCancelled()
    {
        var reports = new List<SysdRequest>();
        var polls = 0;
        await using var sysd = new FakeSysd((id, req) =>
        {
            switch (req.Kind)
            {
                case SysdWire.Kind.WaitDialog:
                    Assert.Equal("he-IL", req.Locale);
                    var batch = Interlocked.Increment(ref polls) switch
                    {
                        1 => new DialogBatch([], new SysdDialog(10, "com.example.cam", "מצלמה", @"C:\i.png", Camera)),
                        2 => new DialogBatch([], new SysdDialog(11, "com.example.app", "Example", string.Empty, new DialogBody.Crash(77, 0xC0000005, string.Empty))),
                        3 => new DialogBatch([], new SysdDialog(12, "com.example.app", "Example", string.Empty, new DialogBody.Unknown(99))),
                        4 => new DialogBatch([11], null),
                        _ => null,
                    };
                    if (batch is null)
                    {
                        Thread.Sleep(20);
                        batch = new DialogBatch([], null);
                    }

                    return TestWire.Encode(new SysdResponse.Dialogs(batch), id);
                case SysdWire.Kind.DialogShown:
                    lock (reports)
                    {
                        reports.Add(req);
                    }

                    return TestWire.Encode(new SysdResponse.DialogShownNoted(), id);
                case SysdWire.Kind.FinishDialog:
                    lock (reports)
                    {
                        reports.Add(req);
                    }

                    return TestWire.Encode(new SysdResponse.DialogFinished(), id);
                default:
                    return FakeSysd.Answer(id, req, []);
            }
        });
        using var waiter = sysd.Client();
        using var reporter = sysd.Client();
        var shown = new RecordingDialogs();
        var pump = new DialogPump(waiter, reporter, shown, Strings, "he-IL", TimeSpan.FromMilliseconds(10), waitMs: 50);
        using var cts = new CancellationTokenSource();
        var run = pump.RunAsync(() => true, cts.Token);

        await Until(() => shown.Closed.Count == 1);
        var (perm, prompt) = Assert.Single(shown.Permissions);
        Assert.Equal("PermissionAskCamera:\u2068מצלמה\u2069", prompt.Question);
        Assert.Equal([DialogChoice.Allow, DialogChoice.AllowOnce, DialogChoice.Deny], prompt.Buttons.Select(b => b.Choice));
        var (crash, report) = Assert.Single(shown.Crashes);
        Assert.Equal(("CrashTitle:Example", "CrashReasonAccessViolation", 77u), (report.Title, report.Explanation, report.Pid));
        Assert.Equal([11ul], shown.Closed);
        Assert.True(crash.IsFinished);
        Assert.Equal(1, pump.OpenCount);

        perm.ReportShown();
        perm.ReportShown();
        perm.Finish(DialogChoice.AllowOnce);
        perm.Finish(DialogChoice.Deny);

        // A cancelled dialog reports nothing when its window closes afterwards.
        crash.Finish(DialogChoice.CrashClose);
        await Until(() => pump.OpenCount == 0);
        await pump.ReportsDone;
        cts.Cancel();
        Assert.Equal(EventPumpEnd.Cancelled, await run);

        lock (reports)
        {
            Assert.Equal(
                [(SysdWire.Kind.FinishDialog, 12ul, DialogChoice.Dismissed), (SysdWire.Kind.DialogShown, 10ul, (ushort)0), (SysdWire.Kind.FinishDialog, 10ul, DialogChoice.AllowOnce)],
                reports.Select(r => (r.Kind, r.DialogId, r.Choice)));
        }
    }

    [Fact]
    public async Task AnOldSysd_EndsThePump_AsUnsupported()
    {
        await using var sysd = FakeSysd.Running();
        using var waiter = sysd.Client();
        using var reporter = sysd.Client();
        var pump = new DialogPump(waiter, reporter, new RecordingDialogs(), Strings, "en-US", TimeSpan.FromMilliseconds(10), waitMs: 50);

        Assert.Equal(EventPumpEnd.Unsupported, await pump.RunAsync(() => true, CancellationToken.None));
    }

    [Fact]
    public async Task WithoutSysd_TheBackgroundPumpStops()
    {
        using var waiter = new SysdClient("andruna-test-none-" + Guid.NewGuid().ToString("N"), TimeSpan.FromMilliseconds(50));
        var pump = new DialogPump(waiter, waiter, new RecordingDialogs(), Strings, "en-US", TimeSpan.FromMilliseconds(10));

        Assert.Equal(EventPumpEnd.ServiceGone, await pump.RunAsync(() => false, CancellationToken.None));
    }
}

public class PermissionPromptTests
{
    private static readonly KeyStrings Strings = new();

    private static SysdDialog Dialog(string group, bool oneTime, params string[] permissions) =>
        new(1, "com.example.app", "Example", @"C:\x\icon.png", new DialogBody.Permission(group, permissions, oneTime));

    [Theory]
    [InlineData("android.permission-group.CAMERA", "PermissionAskCamera")]
    [InlineData("android.permission-group.MICROPHONE", "PermissionAskMicrophone")]
    [InlineData("android.permission-group.LOCATION", "PermissionAskLocation")]
    [InlineData("android.permission-group.CONTACTS", "PermissionAskContacts")]
    [InlineData("android.permission-group.NOTIFICATIONS", "PermissionAskNotifications")]
    [InlineData("android.permission-group.READ_MEDIA_VISUAL", "PermissionAskPhotos")]
    [InlineData("android.permission-group.NEARBY_DEVICES", "PermissionAskNearbyDevices")]
    public void KnownGroups_HaveTheirOwnQuestion(string group, string key)
    {
        var p = PermissionPrompt.For(Dialog(group, false, "android.permission.X"), Strings);
        Assert.Equal(key + ":\u2068Example\u2069", p.Question);
        Assert.Empty(p.Details);
        Assert.Equal(("PermissionWindowTitle", "Example", "com.example.app", @"C:\x\icon.png"), (p.WindowTitle, p.Label, p.Package, p.IconPngPath));
    }

    [Fact]
    public void OneTime_OffersWhileUsing_OnlyThisTime_AndDeny()
    {
        var p = PermissionPrompt.For(Dialog("android.permission-group.CAMERA", true, "android.permission.CAMERA"), Strings);
        Assert.Equal(
            [new PromptButton("PermissionWhileUsing", DialogChoice.Allow), new PromptButton("PermissionOnlyThisTime", DialogChoice.AllowOnce), new PromptButton("PermissionDeny", DialogChoice.Deny)],
            p.Buttons);
    }

    [Fact]
    public void WithoutOneTime_OffersAllowAndDeny()
    {
        var p = PermissionPrompt.For(Dialog("android.permission-group.CONTACTS", false, "android.permission.READ_CONTACTS"), Strings);
        Assert.Equal([new PromptButton("PermissionAllow", DialogChoice.Allow), new PromptButton("PermissionDeny", DialogChoice.Deny)], p.Buttons);
    }

    [Fact]
    public void UnknownGroup_AsksGenerally_AndListsWhatThePermissionsDo()
    {
        var p = PermissionPrompt.For(Dialog("org.example.group.THINGS", false, "android.permission.READ_CONTACTS", "org.example.permission.THING"), Strings);
        Assert.Equal("PermissionAskOther:\u2068Example\u2069", p.Question);
        Assert.Equal(["Perm_READ_CONTACTS", "PermOther"], p.Details);
    }

    [Fact]
    public void ALabelessApp_IsNamedByItsPackage()
    {
        var p = PermissionPrompt.For(Dialog("android.permission-group.CAMERA", true) with { Label = " " }, Strings);
        Assert.Equal("PermissionAskCamera:\u2068com.example.app\u2069", p.Question);
    }
}
