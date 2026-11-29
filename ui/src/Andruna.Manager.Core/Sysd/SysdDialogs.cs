namespace Andruna.Manager.Core.Sysd;

/// <summary>
/// The user's choice in a system dialog (FinishDialog, 0x0022), by dialog
/// type; 0 is always "closed without a choice" (crates/andruna-ipc,
/// proto/dialogs.rs, <c>choice</c>).
/// </summary>
public static class DialogChoice
{
    public const ushort Dismissed = 0;

    /// <summary>Permission: "Allow", or "While using the app" when one-time is offered.</summary>
    public const ushort Allow = 1;

    /// <summary>Permission: "Only this time".</summary>
    public const ushort AllowOnce = 2;

    /// <summary>Permission: "Don't allow".</summary>
    public const ushort Deny = 3;

    public const ushort CrashClose = 1;

    public const ushort CrashOpenAgain = 2;

    public const ushort CrashReport = 3;
}

/// <summary>What a system dialog asks.</summary>
public abstract record DialogBody
{
    private DialogBody()
    {
    }

    /// <summary>A runtime permission request for one permission group (type 1).</summary>
    public sealed record Permission(string Group, IReadOnlyList<string> Permissions, bool OneTime) : DialogBody
    {
        public bool Equals(Permission? other) => other is not null &&
            Group == other.Group && OneTime == other.OneTime && Permissions.SequenceEqual(other.Permissions);

        public override int GetHashCode() => Group.GetHashCode(StringComparison.Ordinal);
    }

    /// <summary>An app process that ended abnormally (type 2).</summary>
    public sealed record Crash(uint Pid, uint ExitCode, string Reason) : DialogBody;

    /// <summary>A type this version does not know; it is answered <see cref="DialogChoice.Dismissed"/>.</summary>
    public sealed record Unknown(ushort Type) : DialogBody;
}

/// <summary>A dialog sysd asks the manager to show, with the app's label (in the requested locale) and icon.</summary>
public sealed record SysdDialog(ulong Id, string Package, string Label, string IconPngPath, DialogBody Body);

/// <summary>One answer to WaitDialog (0x8020): dialogs this process holds that were cancelled, and the next one.</summary>
public sealed record DialogBatch(IReadOnlyList<ulong> Cancelled, SysdDialog? Dialog)
{
    public bool Equals(DialogBatch? other) => other is not null && Dialog == other.Dialog && Cancelled.SequenceEqual(other.Cancelled);

    public override int GetHashCode() => Cancelled.Count;
}

/// <summary>The answer to RequestDialog (0x8023): the choice, and the time from the request until the dialog was on screen.</summary>
public sealed record DialogOutcome(ushort Choice, ulong ShownUs);
