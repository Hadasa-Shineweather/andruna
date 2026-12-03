using System.Globalization;
using System.Runtime.InteropServices;

namespace Andruna.Manager.Core.Localization;

/// <summary>Looks up user-facing text from the per-language resource files.</summary>
public interface IStrings
{
    /// <summary>The string for <paramref name="key"/> in the current language.</summary>
    string Get(string key);

    /// <summary>The string for <paramref name="key"/> with <c>{0}</c>-style arguments filled in.</summary>
    string Format(string key, params object?[] args) =>
        string.Format(CultureInfo.CurrentCulture, Get(key), args);
}

/// <summary>The language choice in settings.</summary>
public enum AppLanguage
{
    System,
    Hebrew,
    English,
}

/// <summary>Maps the language choice to the resource language the app uses.</summary>
public static class Languages
{
    public const string Hebrew = "he-IL";
    public const string English = "en-US";

    /// <summary>
    /// The resource language for a choice. "System" follows the user's Windows
    /// languages (Settings &gt; Time &amp; language &gt; Language, in order): the first
    /// one the app ships (Hebrew or English), English when none is. sysd and the
    /// Android apps follow the same list (ADR 0139).
    /// </summary>
    public static string Resolve(AppLanguage choice, IEnumerable<string> preferredLanguages) => choice switch
    {
        AppLanguage.Hebrew => Hebrew,
        AppLanguage.English => English,
        _ => FirstShipped(preferredLanguages),
    };

    public static bool IsRightToLeft(string languageTag) =>
        CultureInfo.GetCultureInfo(languageTag).TextInfo.IsRightToLeft;

    private static string FirstShipped(IEnumerable<string> preferred)
    {
        foreach (var tag in preferred)
        {
            // "iw" is the legacy code some systems still report for Hebrew.
            var language = tag.Split('-', '_')[0];
            if (language.Equals("he", StringComparison.OrdinalIgnoreCase)
                || language.Equals("iw", StringComparison.OrdinalIgnoreCase))
            {
                return Hebrew;
            }

            if (language.Equals("en", StringComparison.OrdinalIgnoreCase))
            {
                return English;
            }
        }

        return English;
    }

    private const uint MuiLanguageName = 0x8;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetUserPreferredUILanguages(
        uint flags, out uint numLanguages, [Out] char[]? buffer, ref uint bufferLength);

    /// <summary>
    /// The user's preferred UI languages, in order, as Windows' tags (<c>he</c>,
    /// <c>en-US</c>); empty when Windows cannot tell.
    /// </summary>
    public static IReadOnlyList<string> WindowsPreferred()
    {
        uint length = 0;
        if (!GetUserPreferredUILanguages(MuiLanguageName, out _, null, ref length) || length == 0)
        {
            return [];
        }

        var buffer = new char[length];
        if (!GetUserPreferredUILanguages(MuiLanguageName, out _, buffer, ref length))
        {
            return [];
        }

        return new string(buffer, 0, (int)Math.Min(length, (uint)buffer.Length))
            .Split('\0', StringSplitOptions.RemoveEmptyEntries);
    }
}
