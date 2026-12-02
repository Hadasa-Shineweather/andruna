using Andruna.Manager.Core.Localization;

namespace Andruna.Manager.Core.ViewModels;

/// <summary>One requested Android permission, with a plain-language description when one is known.</summary>
public sealed record PermissionItem(string Name, string Description, bool IsSensitive);

public static class Permissions
{
    /// <summary>
    /// Permissions with a description in the resources (key <c>Perm_&lt;NAME&gt;</c>), and
    /// whether Android treats them as dangerous (runtime) permissions.
    /// </summary>
    public static readonly IReadOnlyDictionary<string, bool> Known = new Dictionary<string, bool>(StringComparer.Ordinal)
    {
        ["INTERNET"] = false,
        ["ACCESS_NETWORK_STATE"] = false,
        ["POST_NOTIFICATIONS"] = true,
        ["CAMERA"] = true,
        ["RECORD_AUDIO"] = true,
        ["ACCESS_FINE_LOCATION"] = true,
        ["ACCESS_COARSE_LOCATION"] = true,
        ["READ_CONTACTS"] = true,
        ["READ_EXTERNAL_STORAGE"] = true,
        ["WRITE_EXTERNAL_STORAGE"] = true,
        ["READ_MEDIA_IMAGES"] = true,
        ["READ_MEDIA_VIDEO"] = true,
        ["BLUETOOTH_CONNECT"] = true,
        ["READ_PHONE_STATE"] = true,
        ["VIBRATE"] = false,
        ["WAKE_LOCK"] = false,
        ["RECEIVE_BOOT_COMPLETED"] = false,
        ["FOREGROUND_SERVICE"] = false,
        ["SCHEDULE_EXACT_ALARM"] = false,
        ["USE_EXACT_ALARM"] = false,
        ["MANAGE_EXTERNAL_STORAGE"] = true,
        ["ACCESS_MEDIA_LOCATION"] = true,
        ["READ_CALENDAR"] = true,
        ["WRITE_CALENDAR"] = true,
        ["WRITE_SETTINGS"] = false,
        ["QUERY_ALL_PACKAGES"] = false,
        ["INSTALL_SHORTCUT"] = false,
    };

    private const string AndroidPrefix = "android.permission.";

    /// <summary>Permissions outside <c>android.permission.</c> with a description.</summary>
    private static readonly IReadOnlyDictionary<string, string> Other = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["com.android.launcher.permission.INSTALL_SHORTCUT"] = "INSTALL_SHORTCUT",
    };

    /// <summary>
    /// The suffix of the permission AndroidX declares in every app for its
    /// own non-exported receivers. Only the app itself holds it; Android
    /// does not show it to the user.
    /// </summary>
    private const string OwnReceiverSuffix = ".DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION";

    /// <summary>The description key of a permission, or null.</summary>
    private static string? KeyOf(string name)
    {
        if (Other.TryGetValue(name, out var other))
        {
            return other;
        }

        if (!name.StartsWith(AndroidPrefix, StringComparison.Ordinal))
        {
            return null;
        }

        var shortName = name[AndroidPrefix.Length..];
        // FOREGROUND_SERVICE_<TYPE> (Android 14): a foreground service of one type.
        return shortName.StartsWith("FOREGROUND_SERVICE_", StringComparison.Ordinal) ? "FOREGROUND_SERVICE" : shortName;
    }

    /// <summary>
    /// The permissions as the user reads them: sensitive ones first, then known ones, then the rest by name.
    /// Permissions an app declares for itself under its own package name (<paramref name="package"/>) and
    /// AndroidX's receiver permission are left out, as Android's installer does.
    /// </summary>
    public static IReadOnlyList<PermissionItem> Describe(IEnumerable<string> names, IStrings strings, string? package = null) => names
        .Distinct(StringComparer.Ordinal)
        .Where(n => !n.EndsWith(OwnReceiverSuffix, StringComparison.Ordinal)
            && (package is null || !n.StartsWith(package + ".", StringComparison.Ordinal)))
        .Select(n => KeyOf(n) is { } key && Known.TryGetValue(key, out var sensitive)
            ? new PermissionItem(n, strings.Get("Perm_" + key), sensitive)
            : new PermissionItem(n, strings.Get("PermOther"), false))
        .OrderByDescending(p => p.IsSensitive)
        .ThenBy(p => p.Description == strings.Get("PermOther"))
        .ThenBy(p => p.Name, StringComparer.Ordinal)
        .ToList();
}
