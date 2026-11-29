using Andruna.Manager.Core.Localization;
using Andruna.Manager.Core.Sysd;

namespace Andruna.Manager.Core.Dialogs;

/// <summary>
/// A file picker as the Windows file dialog shows it (ADR 0074): a title
/// that names the app ("Notes wants to open a file"), the button, one
/// filter with the patterns sysd derived from the app's MIME types (or
/// "All files"), and where the dialog starts. The dialog's own controls
/// follow the Windows display language; these texts follow Andruna's.
/// </summary>
public sealed record FilePickerPrompt(
    PickerMode Mode,
    string Title,
    string OkLabel,
    string FileNameLabel,
    string FilterName,
    IReadOnlyList<string> Patterns,
    bool Multiple,
    string SuggestedName,
    string InitialDir)
{
    public bool Equals(FilePickerPrompt? other) => other is not null &&
        (Mode, Title, OkLabel, FileNameLabel, FilterName, Multiple, SuggestedName, InitialDir) ==
        (other.Mode, other.Title, other.OkLabel, other.FileNameLabel, other.FilterName, other.Multiple, other.SuggestedName, other.InitialDir) &&
        Patterns.SequenceEqual(other.Patterns);

    public override int GetHashCode() => Title.GetHashCode(StringComparison.Ordinal);

    /// <summary>The filter as the dialog takes it: <c>*.png;*.jpg</c>, or <c>*.*</c> for all files.</summary>
    public string FilterSpec => Patterns.Count == 0 ? "*.*" : string.Join(';', Patterns);

    /// <summary>The extension a saved file gets when the user types none (create only).</summary>
    public string? DefaultExtension => Mode == PickerMode.Create && Patterns.Count > 0 && Patterns[0].StartsWith("*.", StringComparison.Ordinal)
        ? Patterns[0][2..]
        : null;

    /// <summary>The prompt for a file picker dialog; the app's label is isolated in the title.</summary>
    public static FilePickerPrompt For(SysdDialog dialog, IStrings strings)
    {
        var p = (DialogBody.FilePicker)dialog.Body;
        var label = PermissionPrompt.Isolate(string.IsNullOrWhiteSpace(dialog.Label) ? dialog.Package : dialog.Label);
        var (title, ok) = p.Mode switch
        {
            PickerMode.Create => ("PickerTitleCreate", "PickerButtonSave"),
            PickerMode.OpenTree => ("PickerTitleTree", "PickerButtonTree"),
            _ when p.Multiple => ("PickerTitleOpenMany", "PickerButtonOpen"),
            _ => ("PickerTitleOpen", "PickerButtonOpen"),
        };
        return new FilePickerPrompt(
            p.Mode,
            strings.Format(title, label),
            strings.Get(ok),
            strings.Get("PickerFileNameLabel"),
            strings.Get(FilterKey(p)),
            p.Patterns,
            p.Multiple && p.Mode == PickerMode.Open,
            p.SuggestedName,
            p.InitialDir);
    }

    /// <summary>The filter's name: by the kind of file the app asks for.</summary>
    private static string FilterKey(DialogBody.FilePicker p)
    {
        if (p.Patterns.Count == 0)
        {
            return "PickerTypeAll";
        }

        var tops = p.MimeTypes.Select(m => m.Split('/')[0].ToLowerInvariant()).Distinct().ToList();
        return tops switch
        {
            ["image"] => "PickerTypeImages",
            ["video"] => "PickerTypeVideos",
            ["audio"] => "PickerTypeAudio",
            ["text"] => "PickerTypeText",
            _ => "PickerTypeSupported",
        };
    }
}
