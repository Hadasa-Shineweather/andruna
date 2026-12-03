using Andruna.Manager.Core.Diagnostics;
using Xunit;

namespace Andruna.Manager.Tests;

public class IssueReportTests
{
    private static readonly RedactionContext Pc = new("dana", "DESKTOP-7Q2", [@"C:\Users\dana"]);

    [Fact]
    public void Redact_ReplacesProfilePathsInEveryForm()
    {
        var text = @"root=C:\Users\dana\AppData\Local\Andruna dir=c:/users/DANA/x json=C:\\Users\\dana\\y";
        var r = Redactor.Redact(text, Pc);
        Assert.Equal(@"root=%USERPROFILE%\AppData\Local\Andruna dir=%USERPROFILE%/x json=%USERPROFILE%\\y", r);
    }

    [Fact]
    public void Redact_ReplacesUserAndMachineNamesAsWholeWords()
    {
        var r = Redactor.Redact("user=dana host=DESKTOP-7Q2 Dana's file; danaher and adana stay", Pc);
        Assert.Equal("user=<user> host=<pc> <user>'s file; danaher and adana stay", r);
    }

    [Fact]
    public void Redact_ReplacesEmailsAndSids()
    {
        var r = Redactor.Redact(
            @"from someone.else+tag@mail.example.co.il mutex=Local\Andruna.sysd.S-1-5-21-1004336348-1177238915-682003330-1001.default",
            Pc);
        Assert.Equal(@"from <email> mutex=Local\Andruna.sysd.<sid>.default", r);
    }

    [Fact]
    public void Redact_LeavesShortNamesAndPlainTextAlone()
    {
        var pc = new RedactionContext("a", "x", []);
        const string text = "a crash in x86_64 code at 0x10";
        Assert.Equal(text, Redactor.Redact(text, pc));
    }

    [Fact]
    public void LogExcerpt_KeepsWarningsErrorsAndThePackage()
    {
        var lines = new[]
        {
            "ts=1 level=info event=ready",
            "ts=2 level=warn event=missing_function package=org.a",
            "ts=3 level=info event=host_started package=org.b",
            "ts=4 level=error event=app_crashed package=org.c",
            "ts=5 level=info event=activity_resumed package=org.b",
        };
        Assert.Equal(
            "ts=2 level=warn event=missing_function package=org.a\nts=3 level=info event=host_started package=org.b\nts=4 level=error event=app_crashed package=org.c\nts=5 level=info event=activity_resumed package=org.b",
            LogExcerpt.Select(lines, "org.b"));
        Assert.DoesNotContain("level=info", LogExcerpt.Select(lines, null), StringComparison.Ordinal);
    }

    [Fact]
    public void LogExcerpt_IsShort()
    {
        var lines = Enumerable.Range(0, 100).Select(i => $"ts={i} level=warn " + new string('x', 1000));
        var excerpt = LogExcerpt.Select(lines, null).Split('\n');
        Assert.Equal(LogExcerpt.MaxLines, excerpt.Length);
        Assert.StartsWith("ts=70 ", excerpt[0], StringComparison.Ordinal);
        Assert.All(excerpt, l => Assert.True(l.Length <= LogExcerpt.MaxLineLength + 4));
    }

    [Fact]
    public void Link_ForACrash_CarriesTitleBodyAndBugLabel()
    {
        var c = new IssueContext(IssueKind.Bug, "0.1.0-alpha.1", "10.0.26100.0", "X64", "org.example.app", "App stopped\nSIGSEGV in libfoo.so", "ts=1 level=error event=app_crashed");
        var (url, body) = IssueLink.Build(c);
        Assert.StartsWith(IssueLink.NewIssueUrl + "?title=", url.AbsoluteUri, StringComparison.Ordinal);
        var query = Query(url);
        Assert.Equal("Crash: org.example.app", query["title"]);
        Assert.Equal("bug", query["labels"]);
        Assert.Equal(body, query["body"]);
        Assert.Contains("- Andruna: 0.1.0-alpha.1", body, StringComparison.Ordinal);
        Assert.Contains("- Windows: 10.0.26100.0", body, StringComparison.Ordinal);
        Assert.Contains("- Processor: X64", body, StringComparison.Ordinal);
        Assert.Contains("- App: org.example.app", body, StringComparison.Ordinal);
        Assert.Contains("SIGSEGV in libfoo.so", body, StringComparison.Ordinal);
        Assert.Contains("event=app_crashed", body, StringComparison.Ordinal);
    }

    [Fact]
    public void Link_ForAFeature_HasTheEnhancementLabelAndNoLog()
    {
        var c = new IssueContext(IssueKind.Feature, "0.1.0", "10.0.22631.0", "Arm64", LogExcerpt: "ts=1 level=warn x");
        var (url, body) = IssueLink.Build(c);
        var query = Query(url);
        Assert.Equal("enhancement", query["labels"]);
        Assert.StartsWith("Feature request", query["title"], StringComparison.Ordinal);
        Assert.Contains("- Processor: Arm64", body, StringComparison.Ordinal);
        Assert.DoesNotContain("level=warn", body, StringComparison.Ordinal);
    }

    [Fact]
    public void Link_DropsOldestLogLinesToFit()
    {
        var log = string.Join("\n", Enumerable.Range(0, 400).Select(i => $"ts={i:D3} level=warn event=thing detail={new string('z', 120)}"));
        var c = new IssueContext(IssueKind.Bug, "0.1.0", "10.0", "X64", LogExcerpt: log);
        var (url, body) = IssueLink.Build(c);
        Assert.True(url.AbsoluteUri.Length <= IssueLink.MaxUrlLength, url.AbsoluteUri.Length.ToString());
        Assert.Contains("ts=399 ", body, StringComparison.Ordinal);
        Assert.DoesNotContain("ts=000 ", body, StringComparison.Ordinal);
        // Close to the limit: lines were dropped one at a time.
        Assert.True(url.AbsoluteUri.Length > IssueLink.MaxUrlLength - 1000);
    }

    [Fact]
    public void Link_WithAnOverlongCrashSummary_StillFits()
    {
        var c = new IssueContext(IssueKind.Bug, "0.1.0", "10.0", "X64", "org.a", new string('\u05d0', 20000));
        var (url, _) = IssueLink.Build(c);
        Assert.True(url.AbsoluteUri.Length <= IssueLink.MaxUrlLength);
    }

    [Fact]
    public void ProblemIssue_AsksForTheZipFirst_EvenWhenTheLinkIsAtItsLimit()
    {
        var log = string.Join("\n", Enumerable.Range(0, 2000).Select(i => $"ts={i} level=error event=x detail=\"{new string('y', 40)}\""));
        var c = new IssueContext(IssueKind.Bug, "0.1.0", "10.0", "X64", "org.a", "crash", log);

        var (url, body) = IssueLink.Build(c);

        Assert.True(url.AbsoluteUri.Length <= IssueLink.MaxUrlLength);
        Assert.StartsWith("### Problem report", body, StringComparison.Ordinal);
        Assert.Contains(IssueLink.ZipInstruction, Query(url)["body"], StringComparison.Ordinal);
        Assert.Contains("drag the problem report (the .zip file", IssueLink.ZipInstruction, StringComparison.Ordinal);

        // A feature request has no report to attach.
        var (_, feature) = IssueLink.Build(new IssueContext(IssueKind.Feature, "0.1.0", "10.0", "X64"));
        Assert.DoesNotContain(IssueLink.ZipInstruction, feature, StringComparison.Ordinal);
    }

    [Fact]
    public void StarOnGitHub_OpensTheRepository_AndIssuesAreUnderIt()
    {
        var repo = new Uri(IssueLink.RepositoryUrl);
        Assert.Equal("https", repo.Scheme);
        Assert.Equal("github.com", repo.Host);
        Assert.Equal("/abaye123/andruna", repo.AbsolutePath);
        Assert.Equal(IssueLink.RepositoryUrl + "/issues/new", IssueLink.NewIssueUrl);
    }

    private static Dictionary<string, string> Query(Uri url) =>
        url.Query.TrimStart('?').Split('&')
            .Select(p => p.Split('=', 2))
            .ToDictionary(p => p[0], p => Uri.UnescapeDataString(p[1]));
}
