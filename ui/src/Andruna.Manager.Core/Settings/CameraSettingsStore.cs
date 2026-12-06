namespace Andruna.Manager.Core.Settings;

/// <summary>
/// The camera settings sysd reads at every camera use
/// (crates/andruna-sysd/src/camera_source.rs, ADR 0175), in
/// <c>%LOCALAPPDATA%\Andruna\system\camera-settings.txt</c>: UTF-8
/// <c>key=value</c> lines. <c>image_in_place=yes</c>: the user may choose an
/// image file in place of a camera; anything else, or no file, is off.
/// </summary>
public sealed class CameraSettingsStore(string systemDir)
{
    private const string Key = "image_in_place";

    public string SettingsFile => Path.Combine(systemDir, "camera-settings.txt");

    /// <summary>Whether an image may be chosen in place of a camera (off when the file is missing or unreadable).</summary>
    public bool LoadImageInPlace()
    {
        try
        {
            return Parse(File.ReadAllText(SettingsFile));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }

    /// <summary>Saves the choice, keeping lines this version does not know.</summary>
    public void SaveImageInPlace(bool on)
    {
        var lines = new List<string>();
        try
        {
            lines.AddRange(File.ReadAllLines(SettingsFile)
                .Where(l => !l.Split('=', 2)[0].Trim().Equals(Key, StringComparison.Ordinal) && l.Trim().Length > 0));
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException)
        {
        }

        lines.Add($"{Key}={(on ? "yes" : "no")}");
        Directory.CreateDirectory(systemDir);
        var tmp = SettingsFile + ".tmp";
        File.WriteAllText(tmp, string.Join('\n', lines) + "\n");
        File.Move(tmp, SettingsFile, overwrite: true);
    }

    /// <summary>The last <c>image_in_place</c> line decides; only <c>yes</c> is on.</summary>
    public static bool Parse(string text)
    {
        var on = false;
        foreach (var line in text.Split('\n'))
        {
            var kv = line.Split('=', 2);
            if (kv.Length == 2 && kv[0].Trim() == Key)
            {
                on = kv[1].Trim() == "yes";
            }
        }

        return on;
    }
}
