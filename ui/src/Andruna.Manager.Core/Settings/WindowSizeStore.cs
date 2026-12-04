using System.Text;

namespace Andruna.Manager.Core.Settings;

/// <summary>
/// The size an app's window opens at (ADR 0109), in the order the settings
/// lists show them.
/// </summary>
public enum WindowSizePreset
{
    PhonePortrait,
    PhoneLandscape,
    TabletPortrait,
    TabletLandscape,
    Large,
}

/// <summary>
/// The window choices: a default preset, remembering, per-app presets, and
/// whether title bars take the app's color (ADR 0166).
/// </summary>
public sealed record WindowSizeChoices(WindowSizePreset Default, bool Remember, IReadOnlyDictionary<string, WindowSizePreset> Apps)
{
    /// <summary>
    /// The title bar takes the app's color (the default); false: the Windows
    /// style. sysd applies a change to open windows.
    /// </summary>
    public bool AppTitleBar { get; init; } = true;

    public static WindowSizeChoices Defaults { get; } = new(WindowSizePreset.PhonePortrait, true, new Dictionary<string, WindowSizePreset>());

    /// <summary>The preset chosen for one app, or null when it uses the default.</summary>
    public WindowSizePreset? For(string package) => Apps.TryGetValue(package, out var p) ? p : null;
}

/// <summary>
/// The window size settings sysd reads when it opens an app's window
/// (crates/andruna-sysd/src/wm/settings.rs, ADR 0109), in
/// <c>%LOCALAPPDATA%\Andruna\system</c>: <c>window-settings.txt</c>
/// (written here; it also holds the title bar choice, ADR 0166) and <c>window-sizes\&lt;package&gt;.txt</c>, the size and
/// position sysd saved for an app, which "Reset saved size" deletes.
/// </summary>
public sealed class WindowSizeStore(string systemDir)
{
    public string SettingsFile => Path.Combine(systemDir, "window-settings.txt");

    public string SavedFile(string package) => Path.Combine(systemDir, "window-sizes", package + ".txt");

    /// <summary>The name of a preset in the settings file.</summary>
    public static string Name(WindowSizePreset p) => p switch
    {
        WindowSizePreset.PhonePortrait => "phone_portrait",
        WindowSizePreset.PhoneLandscape => "phone_landscape",
        WindowSizePreset.TabletPortrait => "tablet_portrait",
        WindowSizePreset.TabletLandscape => "tablet_landscape",
        _ => "large",
    };

    public static WindowSizePreset? Parse(string name) =>
        Enum.GetValues<WindowSizePreset>().Cast<WindowSizePreset?>().FirstOrDefault(p => Name(p!.Value) == name.Trim());

    /// <summary>The current choices; a missing or unreadable file gives the defaults.</summary>
    public WindowSizeChoices Load()
    {
        string text;
        try
        {
            text = File.ReadAllText(SettingsFile);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return WindowSizeChoices.Defaults;
        }

        var preset = WindowSizePreset.PhonePortrait;
        var remember = true;
        var appTitleBar = true;
        var apps = new Dictionary<string, WindowSizePreset>(StringComparer.Ordinal);
        foreach (var line in text.Split('\n'))
        {
            var eq = line.IndexOf('=');
            if (eq < 0)
            {
                continue;
            }

            var key = line[..eq].Trim();
            var value = line[(eq + 1)..].Trim();
            if (key == "default" && Parse(value) is { } d)
            {
                preset = d;
            }
            else if (key == "remember" && value is "yes" or "no")
            {
                remember = value == "yes";
            }
            else if (key == "titlebar" && value is "app" or "windows")
            {
                appTitleBar = value == "app";
            }
            else if (key.StartsWith("app.", StringComparison.Ordinal) && key.Length > 4 && Parse(value) is { } a)
            {
                apps[key[4..]] = a;
            }
        }

        return new WindowSizeChoices(preset, remember, apps) { AppTitleBar = appTitleBar };
    }

    /// <summary>Writes the choices; the file is replaced at once, so sysd never reads half of it.</summary>
    public void Save(WindowSizeChoices choices)
    {
        var text = new StringBuilder()
            .Append("default=").Append(Name(choices.Default)).Append('\n')
            .Append("remember=").Append(choices.Remember ? "yes" : "no").Append('\n')
            .Append("titlebar=").Append(choices.AppTitleBar ? "app" : "windows").Append('\n');
        foreach (var (package, preset) in choices.Apps.OrderBy(a => a.Key, StringComparer.Ordinal))
        {
            text.Append("app.").Append(package).Append('=').Append(Name(preset)).Append('\n');
        }

        Directory.CreateDirectory(systemDir);
        var temp = SettingsFile + ".tmp";
        File.WriteAllText(temp, text.ToString(), new UTF8Encoding(false));
        File.Move(temp, SettingsFile, overwrite: true);
    }

    /// <summary>Sets one app's preset (null: the default) and forgets its saved size.</summary>
    public void SetApp(string package, WindowSizePreset? preset)
    {
        var current = Load();
        var apps = new Dictionary<string, WindowSizePreset>(current.Apps, StringComparer.Ordinal);
        if (preset is { } p)
        {
            apps[package] = p;
        }
        else
        {
            apps.Remove(package);
        }

        Save(current with { Apps = apps });
        ResetSaved(package);
    }

    /// <summary>Whether sysd saved a size and position for the app.</summary>
    public bool HasSaved(string package) => File.Exists(SavedFile(package));

    /// <summary>Forgets the app's saved size: its next window opens at its preset.</summary>
    public void ResetSaved(string package)
    {
        var file = SavedFile(package);
        if (File.Exists(file))
        {
            File.Delete(file);
        }
    }
}
