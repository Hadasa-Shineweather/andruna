namespace Andruna.Manager.Core.Platform;

/// <summary>
/// What protects app secrets and app data at rest, as sysd records it in
/// <c>diagnostics\data-protection.txt</c> (ADR 0091, ADR 0092): one
/// <c>key=value</c> per line. <see cref="Keystore"/> is <c>tpm</c>,
/// <c>software</c>, <c>unavailable</c> or empty (not opened yet);
/// <see cref="AppData"/> is <c>encrypted</c>, <c>not_encrypted</c> or empty.
/// The details are sysd's own words (the TPM's description, or why not).
/// </summary>
public sealed record DataProtectionStatus(string Keystore, string KeystoreDetail, string AppData, string AppDataDetail)
{
    public const string FileName = "data-protection.txt";

    public static DataProtectionStatus Parse(IEnumerable<string> lines)
    {
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var line in lines)
        {
            var i = line.IndexOf('=', StringComparison.Ordinal);
            if (i > 0)
            {
                values[line[..i]] = line[(i + 1)..];
            }
        }

        string ValueOf(string key) => values.TryGetValue(key, out var v) ? v : string.Empty;
        return new DataProtectionStatus(ValueOf("keystore"), ValueOf("keystore_detail"), ValueOf("app_data"), ValueOf("app_data_detail"));
    }

    /// <summary>The recorded status; empty values when sysd has not written it.</summary>
    public static DataProtectionStatus Read(AndrunaPaths paths)
    {
        try
        {
            return Parse(File.ReadAllLines(Path.Combine(paths.Diagnostics, FileName)));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return Parse([]);
        }
    }
}
