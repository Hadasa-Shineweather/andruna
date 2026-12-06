using System.Net;
using System.Text.Json;
using Andruna.Manager.Core.Diagnostics;
using Andruna.Manager.Core.Platform;
using Andruna.Manager.Core.Sysd;
using Andruna.Manager.Core.ViewModels;

namespace Andruna.Manager.Tests;

/// <summary>
/// The app page's "Set as installed from Google Play" setting (ADR 0174):
/// read from sysd, changed through sysd, and each change sends the
/// automatic report with trigger "setting".
/// </summary>
public sealed class InstallerSettingTests : IDisposable
{
    private const string Package = "com.example.app";
    private static readonly string Cert = string.Concat(Enumerable.Repeat("ab", 32));
    private static readonly ReportEndpointConfig Endpoint = new(new Uri("https://reports.test/"), "k3y");
    private static readonly KeyStrings Strings = new();
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "andruna-tests-installer-" + Guid.NewGuid().ToString("N"));

    public void Dispose()
    {
        if (Directory.Exists(_dir))
        {
            Directory.Delete(_dir, true);
        }
    }

    /// <summary>A sysd that keeps the choice the way the real one does, for a package on the list or not.</summary>
    private static FakeSysd Sysd(bool listed, List<InstallerChoice> asked, Func<SysdResponse>? setAnswer = null)
    {
        var choice = InstallerChoice.Default;
        return TestServices.PackageSysd([TestServices.Info(Package)], (id, req) =>
        {
            switch (req.Kind)
            {
                case SysdWire.Kind.GetInstallerSource:
                    return TestWire.Encode(new SysdResponse.InstallerSource(new InstallerSourceInfo(choice, listed, 4012, Cert)), id);
                case SysdWire.Kind.SetInstallerSource:
                    asked.Add(req.InstallerChoice);
                    if (setAnswer is not null)
                    {
                        return TestWire.Encode(setAnswer(), id);
                    }

                    choice = req.InstallerChoice;
                    return TestWire.Encode(new SysdResponse.InstallerSource(new InstallerSourceInfo(choice, listed, 4012, Cert)), id);
                default:
                    return null;
            }
        });
    }

    private AppPageServices Services(FakeHttpHandler http) => TestServices.AppPage(new AndrunaPaths(_dir)) with
    {
        InstallerReports = new InstallerReportQueue(Path.Combine(_dir, "installer-reports.jsonl"), new ReportClient(new HttpClient(http), Endpoint)),
        AndrunaVersion = "0.1.0-alpha.2",
    };

    [Fact]
    public async Task TurningOn_GoesThroughSysd_AndSendsTheSettingReport()
    {
        var asked = new List<InstallerChoice>();
        var http = FakeHttpHandler.Returning(HttpStatusCode.Created, """{"ok":true}""");
        await using var sysd = Sysd(listed: false, asked);
        var vm = new AppPageViewModel(Package, new ServiceConnection(sysd.Client(), new FakeHost(true)), Strings, Services(http));
        await vm.LoadAsync();
        Assert.True(vm.ShowsInstallerSource);
        Assert.False(vm.IsInstalledFromPlay);
        Assert.False(vm.IsOnInstallerList);
        Assert.True(vm.CanChangeInstallerSource);

        await vm.SetInstalledFromPlayAsync(true);
        Assert.True(vm.IsInstalledFromPlay);
        Assert.Equal([InstallerChoice.On], asked);
        var (request, body) = Assert.Single(http.Requests);
        Assert.EndsWith("/installer", request.RequestUri!.AbsolutePath, StringComparison.Ordinal);
        using var doc = JsonDocument.Parse(body);
        var root = doc.RootElement;
        Assert.Equal(Package, root.GetProperty("package").GetString());
        Assert.Equal(4012, root.GetProperty("version_code").GetInt64());
        Assert.Equal(Cert, root.GetProperty("cert_sha256").GetString());
        Assert.Equal("0.1.0-alpha.2", root.GetProperty("andruna_version").GetString());
        Assert.Equal("setting", root.GetProperty("trigger").GetString());
        Assert.Equal(0, root.GetProperty("signals").GetArrayLength());
        Assert.Equal("unknown", root.GetProperty("helped").GetString());

        // Off again: back to no choice, a second report.
        await vm.SetInstalledFromPlayAsync(false);
        Assert.False(vm.IsInstalledFromPlay);
        Assert.Equal([InstallerChoice.On, InstallerChoice.Default], asked);
        Assert.Equal(2, http.Requests.Count);

        // The same state again: nothing asked, nothing sent.
        await vm.SetInstalledFromPlayAsync(false);
        Assert.Equal(2, asked.Count);
        Assert.Equal(2, http.Requests.Count);
    }

    /// <summary>A worker that answers only when the test lets it.</summary>
    private sealed class HeldHandler : HttpMessageHandler
    {
        public TaskCompletionSource Received { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);

        public TaskCompletionSource Release { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            Received.TrySetResult();
            await Release.Task.WaitAsync(cancellationToken);
            return new HttpResponseMessage(HttpStatusCode.Created) { Content = new StringContent("""{"ok":true}""") };
        }
    }

    [Fact]
    public async Task TheNewStateShows_WhileTheReportIsStillSending()
    {
        var asked = new List<InstallerChoice>();
        var http = new HeldHandler();
        await using var sysd = Sysd(listed: false, asked);
        var services = TestServices.AppPage(new AndrunaPaths(_dir)) with
        {
            InstallerReports = new InstallerReportQueue(Path.Combine(_dir, "installer-reports.jsonl"), new ReportClient(new HttpClient(http), Endpoint)),
        };
        var vm = new AppPageViewModel(Package, new ServiceConnection(sysd.Client(), new FakeHost(true)), Strings, services);
        await vm.LoadAsync();
        var changed = new List<string?>();
        vm.PropertyChanged += (_, e) => changed.Add(e.PropertyName);

        var set = vm.SetInstalledFromPlayAsync(true);
        await http.Received.Task.WaitAsync(TimeSpan.FromSeconds(10));
        Assert.False(set.IsCompleted);
        Assert.True(vm.IsInstalledFromPlay);
        Assert.True(vm.CanChangeInstallerSource);
        Assert.Contains(nameof(AppPageViewModel.IsInstalledFromPlay), changed);

        http.Release.SetResult();
        await set;
        Assert.True(vm.IsInstalledFromPlay);
    }

    [Fact]
    public async Task AnAppOnTheList_ShowsTheListLine_AndTheUserCanTurnItOff()
    {
        var asked = new List<InstallerChoice>();
        var http = FakeHttpHandler.Returning(HttpStatusCode.Created, """{"ok":true}""");
        await using var sysd = Sysd(listed: true, asked);
        var vm = new AppPageViewModel(Package, new ServiceConnection(sysd.Client(), new FakeHost(true)), Strings, Services(http));
        await vm.LoadAsync();
        Assert.True(vm.IsOnInstallerList);
        Assert.True(vm.IsInstalledFromPlay);

        await vm.SetInstalledFromPlayAsync(false);
        Assert.False(vm.IsInstalledFromPlay);
        await vm.SetInstalledFromPlayAsync(true);
        Assert.True(vm.IsInstalledFromPlay);
        // Off is kept as the user's choice; on follows the list again.
        Assert.Equal([InstallerChoice.Off, InstallerChoice.Default], asked);
    }

    [Fact]
    public async Task ARefusedChange_SaysWhy_AndSendsNothing()
    {
        var asked = new List<InstallerChoice>();
        var http = FakeHttpHandler.Returning(HttpStatusCode.Created, """{"ok":true}""");
        await using var sysd = Sysd(listed: false, asked, () => new SysdResponse.Error(SysdErrorCode.NotInstalled, "gone"));
        var vm = new AppPageViewModel(Package, new ServiceConnection(sysd.Client(), new FakeHost(true)), Strings, Services(http));
        await vm.LoadAsync();

        await vm.SetInstalledFromPlayAsync(true);
        Assert.False(vm.IsInstalledFromPlay);
        Assert.Equal("AppInstallerFailedTitle", vm.Notice?.Title);
        Assert.Empty(http.Requests);
    }

    [Fact]
    public async Task AnOlderSysd_HidesTheSetting()
    {
        await using var sysd = TestServices.PackageSysd([TestServices.Info(Package)]);
        var vm = new AppPageViewModel(Package, new ServiceConnection(sysd.Client(), new FakeHost(true)), Strings,
            TestServices.AppPage(new AndrunaPaths(_dir)));
        await vm.LoadAsync();
        Assert.False(vm.ShowsInstallerSource);
        Assert.False(vm.CanChangeInstallerSource);
    }
}
