namespace Andruna.Manager;

/// <summary>
/// Debug builds only: environment variables that point the manager at a
/// development sysd instance and data tree and at a separate settings file,
/// so screenshots and manual tests never touch the user's real Andruna.
/// Release builds ignore them, unless built with
/// <c>-p:AndrunaDevOverrides=true</c> (measurements of an optimized build
/// against a development sysd; never shipped).
/// <list type="bullet">
/// <item><c>ANDRUNA_MANAGER_INSTANCE</c>: the sysd instance name (as <c>andruna-sysd --instance</c>).</item>
/// <item><c>ANDRUNA_MANAGER_ROOT</c>: the data tree (as <c>andruna-sysd --root</c>).</item>
/// <item><c>ANDRUNA_MANAGER_SETTINGS</c>: the settings file.</item>
/// </list>
/// Everything the manager starts follows them: andruna-launch (Open), sysd
/// when it does not answer and the Start menu shortcuts get <c>--instance</c>
/// and <c>--root</c>; shortcuts go to <c>start-menu</c> in the data tree, as
/// sysd puts them for a <c>--root</c>. The single-instance key and the
/// running mutex include the instance, so a development manager neither
/// hands its command line to the user's manager nor hides it from
/// andruna-launch.
/// </summary>
internal static class DebugOverrides
{
#if DEBUG || ANDRUNA_DEV_OVERRIDES
    public static string? PipeName => Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_INSTANCE") is { Length: > 0 } instance
        ? Core.Sysd.SysdEndpoint.PipeNameForCurrentUser(instance)
        : null;

    public static string? DataRoot => Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_ROOT") is { Length: > 0 } r ? r : null;

    public static string? SettingsPath => Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_SETTINGS") is { Length: > 0 } s ? s : null;

    public static string? Instance => Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_INSTANCE") is { Length: > 0 } i ? i : null;

    /// <summary>
    /// <c>ANDRUNA_MANAGER_NO_SHELL</c>: files the manager saved are not shown
    /// in File Explorer (end-to-end tests, which must not open windows of
    /// the user's shell).
    /// </summary>
    public static bool NoShell => Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_NO_SHELL") == "1";

    /// <summary>The report worker: ANDRUNA_REPORT_ENDPOINT and ANDRUNA_REPORT_KEY, else the built-in one.</summary>
    public static Core.Diagnostics.ReportEndpointConfig? ReportEndpoint =>
        Core.Diagnostics.ReportEndpoint.Resolve(Environment.GetEnvironmentVariable);
#else
    public static Core.Diagnostics.ReportEndpointConfig? ReportEndpoint => Core.Diagnostics.ReportEndpoint.BuiltIn;

    public static bool NoShell => false;

    public static string? PipeName => null;

    public static string? DataRoot => null;

    public static string? SettingsPath => null;

    public static string? Instance => null;
#endif

    /// <summary><c>--instance</c> and <c>--root</c> for what the manager starts, or empty.</summary>
    public static IReadOnlyList<string> InstanceArguments
    {
        get
        {
            var args = new List<string>();
            if (Instance is { } i)
            {
                args.Add("--instance");
                args.Add(i);
            }

            if (DataRoot is { } r)
            {
                args.Add("--root");
                args.Add(r);
            }

            return args;
        }
    }

    /// <summary>Appended to the single-instance key and the running mutex: empty in the product.</summary>
    public static string InstanceSuffix => Instance is { } i ? "." + i : DataRoot is not null ? ".dev" : string.Empty;
}
