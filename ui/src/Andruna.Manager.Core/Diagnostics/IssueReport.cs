using System.Text;
using System.Text.RegularExpressions;

namespace Andruna.Manager.Core.Diagnostics;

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

/// <summary>The project on GitHub.</summary>
public static class ProjectLinks
{
    /// <summary>The project's repository, opened in the browser by "Star us on GitHub".</summary>
    public const string RepositoryUrl = "https://github.com/abaye123/andruna";
}
