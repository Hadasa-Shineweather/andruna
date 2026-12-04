using System.Diagnostics;
using Andruna.Manager.Core.Diagnostics;
using Andruna.Manager.Core.ViewModels;
using Andruna.Manager.Localization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Andruna.Manager.Pages;

/// <summary>
/// "Send report" (ADR 0161): a description, a review of exactly what is
/// sent, then one HTTPS request to the report worker, which files a public
/// GitHub issue. Only offered when a worker is configured.
/// </summary>
public sealed partial class DiagnosticsPage
{
    private async void OnSendReportClick(object sender, RoutedEventArgs e) => await SendReportAsync(SendKind.Problem, Vm.SelectedApp?.Package, null);

    /// <summary>The whole flow; <paramref name="crash"/> comes from the crash dialog.</summary>
    private async Task SendReportAsync(SendKind kind, string? package, CrashToReport? crash, string? description = null, bool reviewOnly = false)
    {
        description ??= string.Empty;
        var includeLog = true;
        while (true)
        {
            if (!reviewOnly)
            {
                var described = await DescribeAsync(kind, package, crash is not null, description);
                if (described is null)
                {
                    return;
                }

                (kind, package, description) = described.Value;
            }

            var review = await ReviewAsync(kind, package, description, crash, includeLog);
            if (review.Choice == ReviewChoice.Cancel)
            {
                return;
            }

            includeLog = review.IncludeLog;
            if (review.Choice == ReviewChoice.Back)
            {
                reviewOnly = false;
                continue;
            }

            await SendAndShowAsync(review.Payload, kind, package, crash);
            return;
        }
    }

    /// <summary>Step 1: what the report is and the user's description.</summary>
    private async Task<(SendKind Kind, string? Package, string Description)?> DescribeAsync(SendKind kind, string? package, bool fromCrash, string description)
    {
        var body = new StackPanel { Spacing = 12, MaxWidth = 560 };
        RadioButtons? kinds = null;
        ComboBox? apps = null;
        if (!fromCrash)
        {
            kinds = new RadioButtons { Header = Loc.Get("SendKindHeader"), MaxColumns = 2 };
            kinds.Items.Add(Loc.Get("SendKindProblem"));
            kinds.Items.Add(Loc.Get("SendKindSuggestion"));
            kinds.SelectedIndex = kind == SendKind.Suggestion ? 1 : 0;
            body.Children.Add(kinds);

            apps = new ComboBox { Header = Loc.Get("SendAppHeader"), MinWidth = 320 };
            apps.Items.Add(Loc.Get("SendAppNone"));
            foreach (var app in Vm.Apps)
            {
                apps.Items.Add(app);
            }

            apps.SelectedItem = Vm.Apps.FirstOrDefault(a => a.Package == package) is { } chosen ? chosen : apps.Items[0];
            body.Children.Add(apps);
        }

        var hint = new TextBlock { TextWrapping = TextWrapping.Wrap, Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"] };
        var text = new TextBox
        {
            Header = Loc.Get("SendDescriptionHeader"),
            AcceptsReturn = true,
            TextWrapping = TextWrapping.Wrap,
            MaxLength = ReportPayloadBuilder.MaxDescription,
            Height = 160,
        };
        text.Text = description;
        ScrollViewer.SetVerticalScrollBarVisibility(text, ScrollBarVisibility.Auto);
        body.Children.Add(text);
        body.Children.Add(hint);

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Loc.Get("SendTitle"),
            Content = new ScrollViewer { Content = body, MaxHeight = 520 },
            PrimaryButtonText = Loc.Get("SendNext"),
            CloseButtonText = Loc.Get("DialogCancel"),
            DefaultButton = ContentDialogButton.Primary,
            FlowDirection = App.FlowDirection,
            RequestedTheme = ActualTheme,
        };

        SendKind Current() => fromCrash ? SendKind.Crash : kinds!.SelectedIndex == 1 ? SendKind.Suggestion : SendKind.Problem;
        void Update()
        {
            var k = Current();
            text.PlaceholderText = Loc.Get(k == SendKind.Suggestion ? "SendDescriptionSuggestionPlaceholder" : "SendDescriptionProblemPlaceholder");
            hint.Text = Loc.Format(k == SendKind.Crash ? "SendDescriptionOptional" : "SendDescriptionRequired", ReportPayloadBuilder.MinDescription);
            dialog.IsPrimaryButtonEnabled = ReportPayloadBuilder.DescriptionOk(k, text.Text);
            if (apps is not null)
            {
                apps.Visibility = Visibility.Visible;
            }
        }

        text.TextChanged += (_, _) => Update();
        if (kinds is not null)
        {
            kinds.SelectionChanged += (_, _) => Update();
        }

        Update();
        if (await dialog.ShowAsync() != ContentDialogResult.Primary)
        {
            return null;
        }

        var chosenPackage = fromCrash ? package : (apps!.SelectedItem as DiagnosticsApp)?.Package;
        return (Current(), chosenPackage, text.Text);
    }

    private enum ReviewChoice
    {
        Send,
        Back,
        Cancel,
    }

    private sealed record Review(ReviewChoice Choice, bool IncludeLog, ReportPayload Payload);

    /// <summary>Step 2: everything that will be sent, after redaction, and the public-issue warning.</summary>
    private async Task<Review> ReviewAsync(SendKind kind, string? package, string description, CrashToReport? crash, bool includeLog)
    {
        ReportPayload Build(bool log) => Vm.BuildSendPayload(kind, package, description, crash?.ExitCode ?? 0, crash?.Reason, log);

        var payload = Build(includeLog);
        var body = new StackPanel { Spacing = 12, MaxWidth = 640 };
        body.Children.Add(new InfoBar
        {
            Severity = InfoBarSeverity.Warning,
            IsOpen = true,
            IsClosable = false,
            Title = Loc.Get("SendPublicTitle"),
            Message = Loc.Get(kind == SendKind.Suggestion ? "SendPublicMessageSuggestion" : "SendPublicMessage"),
        });
        body.Children.Add(new TextBlock { Text = Loc.Get("SendReviewIntro"), TextWrapping = TextWrapping.Wrap });

        // AcceptsReturn before Text: without it a TextBox keeps only the first line.
        var preview = new TextBox
        {
            AcceptsReturn = true,
            IsReadOnly = true,
            TextWrapping = TextWrapping.NoWrap,
            FontFamily = new FontFamily("Consolas"),
            FontSize = 12,
            Height = 260,
            FlowDirection = FlowDirection.LeftToRight,
        };
        preview.Text = payload.Preview();
        ScrollViewer.SetVerticalScrollBarVisibility(preview, ScrollBarVisibility.Auto);
        ScrollViewer.SetHorizontalScrollBarVisibility(preview, ScrollBarVisibility.Auto);
        AutomationHelpers.SetName(preview, Loc.Get("SendReviewIntro"));

        if (kind != SendKind.Suggestion)
        {
            var logBox = new CheckBox { Content = Loc.Get("SendIncludeLog"), IsChecked = includeLog };
            logBox.Click += (_, _) =>
            {
                includeLog = logBox.IsChecked == true;
                payload = Build(includeLog);
                preview.Text = payload.Preview();
            };
            body.Children.Add(logBox);
        }

        body.Children.Add(preview);
        body.Children.Add(new TextBlock
        {
            Text = Loc.Get("SendRedactionNote"),
            TextWrapping = TextWrapping.Wrap,
            Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        });

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Loc.Get("SendReviewTitle"),
            Content = new ScrollViewer { Content = body, MaxHeight = 560 },
            PrimaryButtonText = Loc.Get("SendButton"),
            SecondaryButtonText = Loc.Get("SendBack"),
            CloseButtonText = Loc.Get("DialogCancel"),
            DefaultButton = ContentDialogButton.Close,
            FlowDirection = App.FlowDirection,
            RequestedTheme = ActualTheme,
        };
        var result = await dialog.ShowAsync();
        var choice = result switch
        {
            ContentDialogResult.Primary => ReviewChoice.Send,
            ContentDialogResult.Secondary => ReviewChoice.Back,
            _ => ReviewChoice.Cancel,
        };
        return new Review(choice, includeLog, payload);
    }

    /// <summary>Step 3: sends, then shows the issue or why it failed, with the manual way as the fallback.</summary>
    private async Task SendAndShowAsync(ReportPayload payload, SendKind kind, string? package, CrashToReport? crash)
    {
        var progress = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Loc.Get("SendSendingTitle"),
            Content = new ProgressBar { IsIndeterminate = true, MinWidth = 320 },
            FlowDirection = App.FlowDirection,
            RequestedTheme = ActualTheme,
        };
        _ = progress.ShowAsync();
        SendResult result;
        try
        {
            result = await Vm.SendAsync(payload, App.ReportHttp);
        }
        finally
        {
            progress.Hide();
        }

        if (result.Ok)
        {
            var link = new HyperlinkButton
            {
                Content = Loc.Format(result.Duplicate ? "SendDoneDuplicateLink" : "SendDoneLink", result.Issue!.Value),
            };
            var url = result.IssueUrl!;
            link.Click += (_, _) => Process.Start(new ProcessStartInfo(url.AbsoluteUri) { UseShellExecute = true });
            ShowBar(InfoBarSeverity.Success, Loc.Get("SendDoneTitle"), Loc.Get(result.Duplicate ? "SendDoneDuplicateMessage" : "SendDoneMessage"), link);
            return;
        }

        var message = result.Failure switch
        {
            SendFailure.Blocked => Loc.Get("SendFailedBlocked"),
            SendFailure.TooMany => Loc.Get("SendFailedTooMany"),
            SendFailure.Timeout => Loc.Get("SendFailedTimeout"),
            SendFailure.Network => Loc.Get("SendFailedNetwork"),
            SendFailure.Refused => Loc.Get("SendFailedRefused"),
            SendFailure.Invalid => Loc.Format("SendFailedInvalid", result.Error ?? string.Empty),
            _ => Loc.Get("SendFailedServer"),
        };
        var fallback = new Button { Content = Loc.Get("SendFallbackButton") };
        var issueKind = kind == SendKind.Suggestion ? IssueKind.Feature : IssueKind.Bug;
        fallback.Click += async (_, _) =>
        {
            ReportBar.IsOpen = false;
            await ReportAsync(issueKind, package, crash?.Summary);
        };
        ShowBar(InfoBarSeverity.Error, Loc.Get("SendFailedTitle"), message, fallback);
    }

#if DEBUG
    /// <summary>
    /// Debug builds only, for screenshots: ANDRUNA_MANAGER_DEBUG_SEND_REVIEW
    /// holds a description; the review screen opens for the selected app
    /// with it. ANDRUNA_MANAGER_DEBUG_SEND_CRASH (<c>exit code|reason</c>)
    /// makes it a crash.
    /// </summary>
    private async Task DebugReviewAsync()
    {
        if (Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_DEBUG_SEND_REVIEW") is not { Length: > 0 } description || !Vm.CanSend)
        {
            return;
        }

        CrashToReport? crash = null;
        if (Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_DEBUG_SEND_CRASH") is { Length: > 0 } c)
        {
            var parts = c.Split('|', 2);
            var code = Convert.ToUInt32(parts[0], 16);
            crash = new CrashToReport(Vm.SelectedApp?.Package ?? string.Empty, string.Empty, code, parts.Length > 1 ? parts[1] : string.Empty, true);
        }

        await SendReportAsync(crash is null ? SendKind.Problem : SendKind.Crash, Vm.SelectedApp?.Package, crash, description, reviewOnly: true);
    }
#endif
}

/// <summary>Sets UI Automation names, for screen readers and end-to-end checks.</summary>
internal static class AutomationHelpers
{
    public static void SetName(DependencyObject element, string name) =>
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(element, name);
}
