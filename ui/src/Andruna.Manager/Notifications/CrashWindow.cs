using Andruna.Manager.Core.Dialogs;
using Andruna.Manager.Core.Events;
using Andruna.Manager.Core.Platform;
using Andruna.Manager.Core.Sysd;
using Andruna.Manager.Localization;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;

namespace Andruna.Manager.Notifications;

/// <summary>
/// Shows crash dialogs for AppCrashed events, one per crash, at most a few
/// at a time: only for a sysd without the dialog queue (the dialog queue
/// opens them through <see cref="DialogPresenter"/>).
/// </summary>
internal sealed class CrashPresenter(DispatcherQueue dispatcher) : ICrashPresenter
{
    private const int MaxOpen = 3;
    private static int _open;

    /// <summary>True while any crash dialog is open (the process then stays).</summary>
    public static bool AnyShowing => Volatile.Read(ref _open) > 0;

    public bool IsShowing => AnyShowing;

    public void ShowCrash(CrashReport report) => dispatcher.TryEnqueue(() =>
    {
        if (_open >= MaxOpen)
        {
            return;
        }

        Interlocked.Increment(ref _open);
        var window = new CrashWindow(report);
        window.Closed += (_, _) =>
        {
            Interlocked.Decrement(ref _open);
            App.Instance?.ExitIfIdle();
        };
        window.Activate();
    });
}

/// <summary>
/// The crash dialog (P-23): which app stopped, why in plain language, and
/// what the user can do: open it again, report the problem (the diagnostics
/// page with a problem report for that app), or close. From sysd's dialog
/// queue it reports its first frame and the choice through its session.
/// </summary>
internal sealed class CrashWindow : Window
{
    private bool _rendered;

    public CrashWindow(CrashReport report, DialogSession? session = null)
    {
        Title = Loc.Get("CrashWindowTitle");
        SystemBackdrop = new MicaBackdrop();
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Andruna.ico"));
        if (App.IsRightToLeft)
        {
            NativeWindow.SetRightToLeftLayout(this);
        }

        var scale = NativeWindow.GetScale(this);
        // Wider with the fourth button (Send report).
        var width = App.ReportEndpoint is null ? 520 : 640;
        NativeWindow.CenterOverForeground(this, (int)(width * scale), (int)(300 * scale));
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.IsMaximizable = false;
            p.IsMinimizable = false;
            p.IsResizable = false;
        }

        var reopen = new Button { Content = Loc.Get("CrashReopen"), Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        reopen.Click += (_, _) =>
        {
            session?.Finish(DialogChoice.CrashOpenAgain);
            App.Launcher.TryOpen(report.Package, null, out _);
            Close();
        };
        var reportButton = new Button { Content = Loc.Get("CrashReportButton") };
        reportButton.Click += (_, _) =>
        {
            session?.Finish(DialogChoice.CrashReport);
            // The diagnostics page opens the report for this crash.
            App.Instance?.Show(new LaunchRequest("diagnostics", report.Package) { CrashSummary = $"{report.Title}\n{report.Reason}" });
            Close();
        };
        // Send report (ADR 0161): only when a report worker is configured.
        Button? sendButton = null;
        if (App.ReportEndpoint is not null)
        {
            sendButton = new Button { Content = Loc.Get("SendReportButton") };
            sendButton.Click += (_, _) =>
            {
                session?.Finish(DialogChoice.CrashReport);
                App.Instance?.Show(new LaunchRequest("diagnostics", report.Package)
                {
                    CrashSummary = $"{report.Title}\n{report.Reason}",
                    CrashExitCode = report.ExitCode,
                    CrashReason = report.Reason,
                    SendReport = true,
                });
                Close();
            };
        }

        var close = new Button { Content = Loc.Get("CrashClose") };
        close.Click += (_, _) =>
        {
            session?.Finish(DialogChoice.CrashClose);
            Close();
        };
        if (session is not null)
        {
            Closed += (_, _) => session.Finish(DialogChoice.Dismissed);
            Microsoft.UI.Xaml.Media.CompositionTarget.Rendering += OnRendering;
            void OnRendering(object? sender, object e)
            {
                if (_rendered)
                {
                    return;
                }

                _rendered = true;
                Microsoft.UI.Xaml.Media.CompositionTarget.Rendering -= OnRendering;
                DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, session.ReportShown);
            }
        }

        var root = new Grid
        {
            Padding = new Thickness(24),
            RowSpacing = 12,
            FlowDirection = App.FlowDirection,
            RequestedTheme = DialogTheme.Current,
        };
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        var header = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        header.Children.Add(new FontIcon { Glyph = "", FontSize = 28, Foreground = (Brush)Application.Current.Resources["SystemFillColorCriticalBrush"] });
        header.Children.Add(new TextBlock
        {
            Text = report.Title,
            Style = (Style)Application.Current.Resources["SubtitleTextBlockStyle"],
            TextWrapping = TextWrapping.Wrap,
            VerticalAlignment = VerticalAlignment.Center,
        });
        root.Children.Add(header);

        var body = new StackPanel { Spacing = 8 };
        body.Children.Add(new TextBlock { Text = report.Explanation, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true });
        body.Children.Add(new TextBlock
        {
            Text = Loc.Get("CrashHint"),
            TextWrapping = TextWrapping.Wrap,
            Opacity = 0.75,
            Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        });
        Grid.SetRow(body, 1);
        root.Children.Add(body);

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Right };
        buttons.Children.Add(reopen);
        if (sendButton is not null)
        {
            buttons.Children.Add(sendButton);
        }

        buttons.Children.Add(reportButton);
        buttons.Children.Add(close);
        Grid.SetRow(buttons, 2);
        root.Children.Add(buttons);

        Content = root;
#if DEBUG
        DebugSnapshot.ScheduleIfRequested(root, "ANDRUNA_MANAGER_SNAPSHOT_CRASH");
#endif
    }
}
