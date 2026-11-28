using Andruna.Manager.Core.Dialogs;
using Andruna.Manager.Core.Events;
using Andruna.Manager.Core.Sysd;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace Andruna.Manager.Notifications;

/// <summary>
/// Shows the system dialogs sysd queues (ADR 0070) as windows of their own
/// on the UI thread: permission requests and crash dialogs. Each window
/// reports its first frame and the user's choice through its session.
/// </summary>
internal sealed class DialogPresenter(DispatcherQueue dispatcher) : IDialogPresenter
{
    private const int MaxCrashDialogs = 3;
    private static int _open;
    private readonly Dictionary<ulong, Window> _windows = [];
    private int _crashes;

    /// <summary>True while any system dialog is open (the process then stays).</summary>
    public static bool AnyShowing => Volatile.Read(ref _open) > 0;

    public void ShowPermission(DialogSession session, PermissionPrompt prompt) => dispatcher.TryEnqueue(() =>
        Open(session, new PermissionWindow(session, prompt)));

    public void ShowCrash(DialogSession session, CrashReport report) => dispatcher.TryEnqueue(() =>
    {
        if (_crashes >= MaxCrashDialogs)
        {
            session.Finish(DialogChoice.Dismissed);
            return;
        }

        _crashes++;
        var window = new CrashWindow(report, session);
        window.Closed += (_, _) => _crashes--;
        Open(session, window);
    });

    public void Close(ulong id) => dispatcher.TryEnqueue(() =>
    {
        if (_windows.TryGetValue(id, out var w))
        {
            w.Close();
        }
    });

    private void Open(DialogSession session, Window window)
    {
        Interlocked.Increment(ref _open);
        _windows[session.Id] = window;
        window.Closed += (_, _) =>
        {
            _windows.Remove(session.Id);
            Interlocked.Decrement(ref _open);
            App.Instance?.ExitIfIdle();
        };
        window.Activate();

        // sysd let this process take the foreground for its dialog.
        NativeWindow.SetForeground(window);
    }
}
