using Andruna.Manager.Core.Dialogs;
using Andruna.Manager.Core.Sysd;
using Andruna.Manager.Localization;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics;
using Windows.System;

namespace Andruna.Manager.Notifications;

/// <summary>
/// The runtime permission dialog (P-22, ADR 0070): the app's icon and
/// label, the question for the permission group, and Android's answers as
/// a Windows dialog. No button is the default, so Enter does not grant;
/// Escape and the close button answer "dismissed" (Android's back key).
/// The first drawn frame is reported to sysd (the request-to-visible time).
/// </summary>
internal sealed class PermissionWindow : Window
{
    private const int Width = 440;
    private readonly DialogSession? _session;
    private bool _rendered;

    /// <summary>
    /// Creates and closes one dialog that is never shown, so the first real
    /// request in a background manager does not pay for loading the window,
    /// XAML and control code (measured in spike S6).
    /// </summary>
    public static void WarmUp()
    {
        var prompt = new PermissionPrompt(" ", " ", new[] { " " }, " ", "a.b", string.Empty,
            new[] { new PromptButton(" ", DialogChoice.Allow), new PromptButton(" ", DialogChoice.Deny) });
        new PermissionWindow(null, prompt).Close();
    }

    public PermissionWindow(DialogSession? session, PermissionPrompt prompt)
    {
        _session = session;
        Title = prompt.WindowTitle;
        SystemBackdrop = new MicaBackdrop();
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Andruna.ico"));
        if (App.IsRightToLeft)
        {
            NativeWindow.SetRightToLeftLayout(this);
        }

        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.IsMaximizable = false;
            p.IsMinimizable = false;
            p.IsResizable = false;
        }

        var root = new Grid
        {
            Padding = new Thickness(24, 20, 24, 24),
            RowSpacing = 16,
            FlowDirection = App.FlowDirection,
            RequestedTheme = DialogTheme.Current,
        };
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        root.Children.Add(AppIcon(prompt.IconPngPath));

        var question = new TextBlock
        {
            Text = prompt.Question,
            Style = (Style)Application.Current.Resources["SubtitleTextBlockStyle"],
            FontSize = 18,
            TextWrapping = TextWrapping.Wrap,
            TextAlignment = TextAlignment.Center,
            HorizontalAlignment = HorizontalAlignment.Center,
        };
        Grid.SetRow(question, 1);
        root.Children.Add(question);

        if (prompt.Details.Count > 0)
        {
            var details = new StackPanel { Spacing = 4 };
            foreach (var d in prompt.Details)
            {
                details.Children.Add(new TextBlock { Text = d, TextWrapping = TextWrapping.Wrap, Opacity = 0.8 });
            }

            Grid.SetRow(details, 2);
            root.Children.Add(details);
        }

        var buttons = new StackPanel { Spacing = 8 };
        foreach (var b in prompt.Buttons)
        {
            var button = new Button { Content = b.Text, HorizontalAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(12, 8, 12, 8) };
            var choice = b.Choice;
            button.Click += (_, _) => Answer(choice);
            buttons.Children.Add(button);
        }

        Grid.SetRow(buttons, 3);
        root.Children.Add(buttons);

        var escape = new KeyboardAccelerator { Key = VirtualKey.Escape };
        escape.Invoked += (_, e) =>
        {
            e.Handled = true;
            Answer(DialogChoice.Dismissed);
        };
        root.KeyboardAccelerators.Add(escape);

        Content = root;
        var scale = NativeWindow.GetScale(this);
        var height = 150 + (prompt.Buttons.Count * 44) + (prompt.Details.Count * 22) + (prompt.Question.Length > 60 ? 26 : 0);
        NativeWindow.CenterOverForeground(this, (int)(Width * scale), (int)(height * scale));
        root.Loaded += (_, _) => FitHeight(root, scale);
        if (_session is null)
        {
            return;
        }

        Closed += (_, _) => _session.Finish(DialogChoice.Dismissed);

        // The first frame after activation: the dialog is on screen.
        Microsoft.UI.Xaml.Media.CompositionTarget.Rendering += OnRendering;
#if DEBUG
        DebugSnapshot.ScheduleIfRequested(root, "ANDRUNA_MANAGER_SNAPSHOT_DIALOG");
#endif
    }

    private void Answer(ushort choice)
    {
        _session?.Finish(choice);
        Close();
    }

    private void OnRendering(object? sender, object e)
    {
        if (_rendered)
        {
            return;
        }

        _rendered = true;
        Microsoft.UI.Xaml.Media.CompositionTarget.Rendering -= OnRendering;

        // Rendering runs before the frame is composed; the next idle turn of
        // the UI thread comes after it was handed to the compositor.
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => _session?.ReportShown());
    }

    private void FitHeight(FrameworkElement root, double scale)
    {
        root.Measure(new Windows.Foundation.Size(Width, double.PositiveInfinity));
        var client = AppWindow.ClientSize;
        var want = (int)Math.Ceiling(root.DesiredSize.Height * scale);
        if (Math.Abs(client.Height - want) > 2)
        {
            var frame = AppWindow.Size.Height - client.Height;
            AppWindow.Resize(new SizeInt32(AppWindow.Size.Width, want + frame));
        }
    }

    private static FrameworkElement AppIcon(string png)
    {
        if (!string.IsNullOrEmpty(png) && File.Exists(png))
        {
            return new Image
            {
                Source = new BitmapImage(new Uri(png)) { DecodePixelWidth = 96 },
                Width = 48,
                Height = 48,
                HorizontalAlignment = HorizontalAlignment.Center,
            };
        }

        return new FontIcon { Glyph = "", FontSize = 40, HorizontalAlignment = HorizontalAlignment.Center };
    }
}

/// <summary>The theme of the system dialogs: the manager's setting.</summary>
internal static class DialogTheme
{
    public static ElementTheme Current => App.StartupSettings.Theme switch
    {
        Core.Settings.AppTheme.Light => ElementTheme.Light,
        Core.Settings.AppTheme.Dark => ElementTheme.Dark,
        _ => ElementTheme.Default,
    };
}
