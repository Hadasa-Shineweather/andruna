using Andruna.Manager.Core.Localization;
using Andruna.Manager.Core.Platform;
using Andruna.Manager.Core.Sysd;

namespace Andruna.Manager.Core.ViewModels;

/// <summary>
/// Opening an installed app, the one code path behind the app page's Open
/// button and the library's: andruna-launch with the package, as its Start
/// menu shortcut does.
/// </summary>
public static class AppOpening
{
    /// <summary>
    /// Whether the app can be opened: sysd lists a launcher activity for it,
    /// or reported only its name (an older sysd), when andruna-launch is the
    /// one to tell.
    /// </summary>
    public static bool CanOpen(PackageInfo? info) => info is null || info.LauncherActivities.Count > 0;

    /// <summary>Starts the app. Returns null when andruna-launch ran, else what to tell the user.</summary>
    public static UserMessage? Open(IAppLauncher launcher, IStrings strings, string package, string title) =>
        launcher.TryOpen(package, null, out var error)
            ? null
            : new UserMessage(strings.Get("AppOpenFailedTitle"), strings.Format("AppOpenFailedMessage", title, error ?? string.Empty));
}
