using System.Text;
using System.Text.RegularExpressions;

namespace Andruna.Manager.Core.Diagnostics;

/// <summary>What the user reports: a problem (label <c>bug</c>) or an idea (label <c>enhancement</c>).</summary>
public enum IssueKind
{
    Bug,
    Feature,
}

/// <summary>
/// The personal data of this PC that a problem report must not carry: the
/// user name, the machine name and the user profile's paths.
/// </summary>
public sealed record RedactionContext(string UserName, string MachineName, IReadOnlyList<string> ProfilePaths)
{
    /// <summary>The current user and PC.</summary>
    public static RedactionContext Current()
    {
        var paths = new List<string>();
        foreach (var p in new[]
                 {
                     Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
                     Environment.GetEnvironmentVariable("USERPROFILE"),
                 })
        {
            if (!string.IsNullOrEmpty(p) && !paths.Contains(p, StringComparer.OrdinalIgnoreCase))
            {
                paths.Add(p);
            }
        }

        return new RedactionContext(Environment.UserName, Environment.MachineName, paths);
    }
}

/// <summary>
/// Removes personal data from report text: paths under the user profile
/// (replaced by <c>%USERPROFILE%</c>), e-mail addresses, Windows account
/// SIDs, IPv4 and IPv6 addresses (not loopback or unspecified ones), MAC
/// addresses, Wi-Fi network names written as <c>ssid=</c>, the user name
/// and the machine name (as whole words).
/// </summary>
public static partial class Redactor
{
    public const string ProfileToken = "%USERPROFILE%";
    public const string UserToken = "<user>";
    public const string MachineToken = "<pc>";
    public const string EmailToken = "<email>";
    public const string SidToken = "<sid>";
    public const string IpToken = "<ip>";
    public const string MacToken = "<mac>";
    public const string SsidToken = "<wifi>";

    [GeneratedRegex(@"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}")]
    private static partial Regex Email();

    [GeneratedRegex(@"S-1-5-21(-\d+){1,4}")]
    private static partial Regex Sid();

    private const string Octet = @"(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)";

    [GeneratedRegex(@"(?<![\w.])" + Octet + @"(?:\." + Octet + @"){3}(?![\w]|\.\d)")]
    private static partial Regex Ipv4();

    // Full (8 groups) or compressed (with "::") forms; a lone "::" or
    // C++ / Rust paths ("std::vector") have no hex groups on both sides or
    // contain letters past "f", and are left alone.
    [GeneratedRegex(@"(?<![\w:.])(?:(?:[0-9A-Fa-f]{1,4}:){7}[0-9A-Fa-f]{1,4}|(?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4}){0,6})?::(?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4}){0,6})?)(?:%[\w]+)?(?![\w:.])")]
    private static partial Regex Ipv6();

    [GeneratedRegex(@"(?<![\w:-])[0-9A-Fa-f]{2}([:-])[0-9A-Fa-f]{2}(?:\1[0-9A-Fa-f]{2}){4}(?![\w:-])")]
    private static partial Regex Mac();

    [GeneratedRegex(@"(?i)(\b(?:b?ssid|wifi_name|wlan_name|network_name)\s*[=:]\s*)(""[^""\n]*""|'[^'\n]*'|[^\s,;]+)")]
    private static partial Regex Ssid();

    [GeneratedRegex("[‎‏⁦-⁩]")]
    private static partial Regex BidiControls();

    public static string Redact(string text, RedactionContext context)
    {
        if (string.IsNullOrEmpty(text))
        {
            return text;
        }

        // Reports are plain text (a .zip, an issue): the bidi controls the UI
        // strings carry (isolates U+2066..U+2069, marks U+200E and U+200F, the
        // non-breaking hyphen of versions) only lay out the window's text.
        text = BidiControls().Replace(text, string.Empty).Replace('‑', '-');

        // Longest first, so a nested profile path is replaced whole.
        foreach (var path in context.ProfilePaths.Where(p => p.Length > 3).OrderByDescending(p => p.Length))
        {
            var trimmed = path.TrimEnd('\\', '/');
            foreach (var form in new[] { trimmed, trimmed.Replace('\\', '/'), trimmed.Replace("\\", "\\\\", StringComparison.Ordinal) })
            {
                text = text.Replace(form, ProfileToken, StringComparison.OrdinalIgnoreCase);
            }
        }

        text = Email().Replace(text, EmailToken);
        text = Sid().Replace(text, SidToken);
        text = Ssid().Replace(text, m => m.Groups[1].Value + SsidToken);
        text = Mac().Replace(text, MacToken);
        text = Ipv6().Replace(text, m => IsPrivateIpv6(m.Value) ? IpToken : m.Value);
        text = Ipv4().Replace(text, m => m.Value.StartsWith("127.", StringComparison.Ordinal) || m.Value == "0.0.0.0" ? m.Value : IpToken);
        text = ReplaceWord(text, context.UserName, UserToken);
        text = ReplaceWord(text, context.MachineName, MachineToken);
        return text;
    }

    /// <summary>
    /// Whether an IPv6-looking match is an address worth hiding: at least
    /// two hex groups with a digit among them, and not loopback (<c>::1</c>).
    /// </summary>
    private static bool IsPrivateIpv6(string match)
    {
        var address = match.Split('%')[0];
        if (address is "::1" or "::")
        {
            return false;
        }

        var groups = address.Split(':', StringSplitOptions.RemoveEmptyEntries);
        return groups.Length >= 2 && address.Any(char.IsAsciiDigit);
    }

    /// <summary>
    /// Replaces <paramref name="word"/> where it is not part of a longer word
    /// (letters, digits, <c>_</c>), ignoring case. Names shorter than two
    /// characters are left alone: they would match ordinary text.
    /// </summary>
    private static string ReplaceWord(string text, string word, string token)
    {
        if (string.IsNullOrWhiteSpace(word) || word.Length < 2)
        {
            return text;
        }

        var pattern = @"(?<![\p{L}\p{N}_])" + Regex.Escape(word) + @"(?![\p{L}\p{N}_])";
        return Regex.Replace(text, pattern, token, RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
    }
}

/// <summary>The short log excerpt an issue carries.</summary>
public static class LogExcerpt
{
    public const int MaxLines = 30;
    public const int MaxLineLength = 300;

    /// <summary>
    /// The last <see cref="MaxLines"/> warnings and errors, and lines that
    /// name <paramref name="package"/>, of <paramref name="lines"/> (oldest
    /// first); each cut at <see cref="MaxLineLength"/> characters.
    /// </summary>
    public static string Select(IEnumerable<string> lines, string? package)
    {
        var picked = lines
            .Where(l => l.Contains("level=warn", StringComparison.Ordinal)
                        || l.Contains("level=error", StringComparison.Ordinal)
                        || (!string.IsNullOrEmpty(package) && l.Contains(package, StringComparison.Ordinal)))
            .TakeLast(MaxLines)
            .Select(l => l.Length > MaxLineLength ? l[..MaxLineLength] + " ..." : l);
        return string.Join("\n", picked);
    }
}

/// <summary>What a new issue is prefilled with.</summary>
public sealed record IssueContext(
    IssueKind Kind,
    string AndrunaVersion,
    string WindowsVersion,
    string Architecture,
    string? Package = null,
    string? CrashSummary = null,
    string LogExcerpt = "");

/// <summary>
/// The link that opens a new GitHub issue with its title, body and label
/// filled in. Nothing is sent: the browser opens the page and the user
/// reviews, edits and submits it (signed in to GitHub there, or not at
/// all). The text is redacted before it gets here.
/// </summary>
public static class IssueLink
{
    /// <summary>The project's repository, opened in the browser by "Star us on GitHub".</summary>
    public const string RepositoryUrl = "https://github.com/abaye123/andruna";

    public const string NewIssueUrl = RepositoryUrl + "/issues/new";

    /// <summary>
    /// The longest link opened. Browsers take longer ones, but GitHub
    /// refuses very long query strings; 8000 characters is safe.
    /// </summary>
    public const int MaxUrlLength = 8000;

    /// <summary>
    /// What a problem's issue asks for first: the browser cannot attach the
    /// .zip, so the user drags it in. English, as the issues are public.
    /// </summary>
    public const string ZipInstruction = "Please drag the problem report (the .zip file that Andruna just showed in File Explorer) into this box before you submit. It has the full logs we need.";

    public static string Label(IssueKind kind) => kind == IssueKind.Bug ? "bug" : "enhancement";

    public static string Title(IssueContext c) => c.Kind switch
    {
        IssueKind.Feature => "Feature request: ",
        _ when !string.IsNullOrEmpty(c.Package) && !string.IsNullOrEmpty(c.CrashSummary) => $"Crash: {c.Package}",
        _ when !string.IsNullOrEmpty(c.Package) => $"Problem with {c.Package}: ",
        _ => "Problem: ",
    };

    /// <summary>The issue's body with <paramref name="excerpt"/> as its log excerpt.</summary>
    public static string Body(IssueContext c, string excerpt)
    {
        var b = new StringBuilder();
        if (c.Kind == IssueKind.Feature)
        {
            b.AppendLine("### What would you like Andruna to do?").AppendLine().AppendLine().AppendLine();
            b.AppendLine("### Why (the app or task it is for)").AppendLine().AppendLine().AppendLine();
        }
        else
        {
            // First, so the link's length limit never cuts it (only the log excerpt is shortened).
            b.AppendLine("### Problem report").AppendLine().AppendLine(ZipInstruction).AppendLine();
            b.AppendLine("### What happened").AppendLine().AppendLine().AppendLine();
            b.AppendLine("### Steps to reproduce").AppendLine().AppendLine("1. ").AppendLine();
            b.AppendLine("### What you expected").AppendLine().AppendLine().AppendLine();
        }

        b.AppendLine("### Environment").AppendLine();
        b.AppendLine($"- Andruna: {c.AndrunaVersion}");
        b.AppendLine($"- Windows: {c.WindowsVersion}");
        b.AppendLine($"- Processor: {c.Architecture}");
        if (!string.IsNullOrEmpty(c.Package))
        {
            b.AppendLine($"- App: {c.Package}");
        }

        if (!string.IsNullOrEmpty(c.CrashSummary))
        {
            b.AppendLine().AppendLine("### Crash").AppendLine().AppendLine("```").AppendLine(c.CrashSummary.Trim()).AppendLine("```");
        }

        if (!string.IsNullOrEmpty(excerpt) && c.Kind == IssueKind.Bug)
        {
            b.AppendLine().AppendLine("### Log excerpt").AppendLine().AppendLine("```").AppendLine(excerpt.TrimEnd()).AppendLine("```");
        }

        return b.ToString();
    }

    /// <summary>
    /// The link, and the body it carries. The log excerpt loses its oldest
    /// lines until the link fits <see cref="MaxUrlLength"/>; without room
    /// for any of it, it is left out.
    /// </summary>
    public static (Uri Url, string Body) Build(IssueContext c)
    {
        var lines = c.LogExcerpt.Replace("\r\n", "\n", StringComparison.Ordinal).Split('\n', StringSplitOptions.RemoveEmptyEntries).ToList();
        while (true)
        {
            var excerpt = string.Join("\n", lines);
            var body = Body(c, excerpt);
            var url = Url(Title(c), body, Label(c.Kind));
            if (url.Length <= MaxUrlLength)
            {
                return (new Uri(url), body);
            }

            if (lines.Count == 0)
            {
                // Only an overlong crash summary (or package) can get here:
                // shorten the summary, then leave it out.
                var summary = c.CrashSummary ?? string.Empty;
                c = summary.Length > 200
                    ? c with { CrashSummary = summary[..(summary.Length / 2)] + " ..." }
                    : c with { CrashSummary = null, Package = c.Package is { Length: > 200 } p ? p[..200] : c.Package };
                continue;
            }

            lines.RemoveAt(0);
        }
    }

    private static string Url(string title, string body, string label) =>
        $"{NewIssueUrl}?title={Uri.EscapeDataString(title)}&body={Uri.EscapeDataString(body)}&labels={Uri.EscapeDataString(label)}";
}
