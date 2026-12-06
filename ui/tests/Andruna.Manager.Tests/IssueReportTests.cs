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
    public void StarOnGitHub_OpensTheRepository()
    {
        var repo = new Uri(ProjectLinks.RepositoryUrl);
        Assert.Equal("https", repo.Scheme);
        Assert.Equal("github.com", repo.Host);
        Assert.Equal("/abaye123/andruna", repo.AbsolutePath);
    }
}
