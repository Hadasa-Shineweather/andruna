using System.Net;
using System.Text.Json;
using Andruna.Manager.Core.Diagnostics;

namespace Andruna.Manager.Tests;

public sealed class InstallerReportTests : IDisposable
{
    private static readonly ReportEndpointConfig Endpoint = new(new Uri("https://reports.test/"), "k3y");
    private static readonly string Cert = string.Concat(Enumerable.Repeat("AB", 32));
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "andruna-installer-tests-" + Guid.NewGuid().ToString("N"));

    private string QueueFile => Path.Combine(_dir, "installer-reports.jsonl");

    public void Dispose()
    {
        if (Directory.Exists(_dir))
        {
            Directory.Delete(_dir, recursive: true);
        }
    }

    private static InstallerReportPayload Payload(InstallerTrigger trigger = InstallerTrigger.Dialog, InstallerHelped helped = InstallerHelped.Yes) =>
        InstallerReportPayload.Build("com.example.bank", 4012, Cert, "0.1.0-alpha.2", trigger, ["exit", "store_intent", "made_up"], helped);

    [Fact]
    public void Payload_HasExactlyTheWorkersFields()
    {
        using var doc = JsonDocument.Parse(Payload().ToJson());
        var names = doc.RootElement.EnumerateObject().Select(p => p.Name).ToArray();
        Assert.Equal(new[] { "package", "version_code", "cert_sha256", "andruna_version", "trigger", "signals", "helped" }, names);
        Assert.Equal(4012, doc.RootElement.GetProperty("version_code").GetInt64());
        Assert.Equal(Cert.ToLowerInvariant(), doc.RootElement.GetProperty("cert_sha256").GetString());
        Assert.Equal("dialog", doc.RootElement.GetProperty("trigger").GetString());
        Assert.Equal(new[] { "store_intent", "exit" }, doc.RootElement.GetProperty("signals").EnumerateArray().Select(e => e.GetString()).ToArray());
        Assert.Equal("yes", doc.RootElement.GetProperty("helped").GetString());
    }

    [Fact]
    public void Payload_ByHand_CarriesNoSignals()
    {
        var p = Payload(InstallerTrigger.Setting, InstallerHelped.Unknown);
        Assert.Equal(("setting", "unknown"), (p.Trigger, p.Helped));
        Assert.Empty(p.Signals);
    }

    [Fact]
    public async Task Submit_PostsToInstaller_WithTheKey_AndKeepsNothingOnSuccess()
    {
        var http = FakeHttpHandler.Returning(HttpStatusCode.Created, """{"ok":true,"issue":7,"url":"https://github.com/abaye123/andruna/issues/7","duplicate":false,"error":null}""");
        var queue = new InstallerReportQueue(QueueFile, new ReportClient(new HttpClient(http), Endpoint));

        var result = await queue.SubmitAsync(Payload());

        Assert.True(result!.Ok);
        var (request, body) = Assert.Single(http.Requests);
        Assert.Equal("https://reports.test/installer", request.RequestUri!.ToString());
        Assert.Equal("k3y", request.Headers.GetValues("X-Report-Key").Single());
        Assert.Equal(Payload().ToJson(), body);
        Assert.Empty(queue.Pending());
        Assert.False(File.Exists(QueueFile));
    }

    [Fact]
    public async Task NetworkFailure_IsQueued_RetriedAtStart_AtMostThreeAttempts()
    {
        var http = new FakeHttpHandler((_, _) => throw new HttpRequestException("no network"));
        var queue = new InstallerReportQueue(QueueFile, new ReportClient(new HttpClient(http), Endpoint));

        Assert.Equal(SendFailure.Network, (await queue.SubmitAsync(Payload()))!.Failure);
        Assert.Equal(1, Assert.Single(queue.Pending()).Attempts);

        // The next start: attempt 2 fails, the report stays.
        var next = new InstallerReportQueue(QueueFile, new ReportClient(new HttpClient(http), Endpoint));
        Assert.Equal(0, await next.FlushAsync());
        Assert.Equal(2, Assert.Single(next.Pending()).Attempts);

        // The start after: attempt 3 fails, the report is dropped.
        Assert.Equal(0, await next.FlushAsync());
        Assert.Empty(next.Pending());
        Assert.Equal(3, http.Requests.Count);
    }

    [Fact]
    public async Task QueuedReport_IsSentAtTheNextStart()
    {
        var offline = new FakeHttpHandler((_, _) => throw new HttpRequestException("no network"));
        await new InstallerReportQueue(QueueFile, new ReportClient(new HttpClient(offline), Endpoint)).SubmitAsync(Payload());

        var online = FakeHttpHandler.Returning(HttpStatusCode.OK, """{"ok":true,"issue":7,"url":"https://github.com/abaye123/andruna/issues/7","duplicate":true,"error":null}""");
        var queue = new InstallerReportQueue(QueueFile, new ReportClient(new HttpClient(online), Endpoint));
        Assert.Equal(1, await queue.FlushAsync());
        Assert.Equal(Payload().ToJson(), Assert.Single(online.Requests).Body);
        Assert.Empty(queue.Pending());
    }

    [Theory]
    [InlineData(HttpStatusCode.BadRequest)]
    [InlineData(HttpStatusCode.Unauthorized)]
    [InlineData(HttpStatusCode.TooManyRequests)]
    public async Task RefusedReport_IsNotKept(HttpStatusCode status)
    {
        var http = FakeHttpHandler.Returning(status, """{"ok":false,"issue":null,"url":null,"duplicate":false,"error":"x"}""");
        var queue = new InstallerReportQueue(QueueFile, new ReportClient(new HttpClient(http), Endpoint));
        Assert.False((await queue.SubmitAsync(Payload()))!.Ok);
        Assert.Empty(queue.Pending());
    }

    [Fact]
    public async Task ServerFailure_IsQueued()
    {
        var http = FakeHttpHandler.Returning(HttpStatusCode.BadGateway, """{"ok":false,"issue":null,"url":null,"duplicate":false,"error":"github_error"}""");
        var queue = new InstallerReportQueue(QueueFile, new ReportClient(new HttpClient(http), Endpoint));
        await queue.SubmitAsync(Payload());
        Assert.Single(queue.Pending());
    }

    [Fact]
    public async Task WithoutAWorker_NothingIsSentOrKept()
    {
        var queue = new InstallerReportQueue(QueueFile, null);
        Assert.Null(await queue.SubmitAsync(Payload()));
        Assert.Empty(queue.Pending());
    }

    [Fact]
    public async Task DamagedLines_AreDropped_TheRestStillGo()
    {
        Directory.CreateDirectory(_dir);
        var good = JsonSerializer.Serialize(new InstallerReportQueue.Entry(Payload(), 1));
        await File.WriteAllLinesAsync(QueueFile, ["{not json", good, string.Empty]);
        var queue = new InstallerReportQueue(QueueFile, null);
        Assert.Single(queue.Pending());
    }
}
