using System.Diagnostics;
using Andruna.Manager.Core.Diagnostics;
using Andruna.Manager.Core.ViewModels;
using Andruna.Manager.Localization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Navigation;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Andruna.Manager.Pages;

/// <summary>
/// From the crash dialog: the app and the crash to report; with
/// <paramref name="Send"/>, through "Send report" (ADR 0161).
/// </summary>
internal sealed record CrashToReport(string Package, string Summary, uint ExitCode = 0, string? Reason = null, bool Send = false);

/// <summary>
/// Diagnostics (M-3); the navigation parameter may name the app to show
/// first, or a crash to report (<see cref="CrashToReport"/>).
/// </summary>
public sealed partial class DiagnosticsPage : Page
{
    private bool _syncing;

    public DiagnosticsPage()
    {
        Vm = new DiagnosticsViewModel(App.Service, App.NewEventsClient, App.Paths, Loc.Strings, App.Language, App.Identity.Version)
        {
            SendEndpoint = App.ReportEndpoint,
        };
        InitializeComponent();
        LogChoice.Items.Add(Loc.Get("DiagLogSysd"));
        LogChoice.Items.Add(Loc.Get("DiagLogHost"));
        LogChoice.SelectedIndex = 0;
    }

    public DiagnosticsViewModel Vm { get; }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is CrashToReport crash)
        {
            await LoadAsync(crash.Package);
            if (crash.Send && Vm.CanSend)
            {
                await SendReportAsync(SendKind.Crash, crash.Package, crash);
            }
            else
            {
                await ReportAsync(IssueKind.Bug, crash.Package, crash.Summary);
            }

            return;
        }

        await LoadAsync(e.Parameter as string);
#if DEBUG
        await DebugReviewAsync();
        await DebugReportAsync();
#endif
    }

    private async Task LoadAsync(string? package)
    {
        await Vm.LoadAsync(string.IsNullOrEmpty(package) ? Vm.SelectedApp?.Package : package);
        _syncing = true;
        AppChoice.SelectedItem = Vm.SelectedApp;
        _syncing = false;
    }

    private void OnAppChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_syncing && AppChoice.SelectedItem is DiagnosticsApp app)
        {
            Vm.SelectedApp = app;
        }
    }

    private void OnLogChanged(object sender, SelectionChangedEventArgs e) => Vm.SelectedLog = LogChoice.SelectedIndex;

    private async void OnRefreshClick(object sender, RoutedEventArgs e) => await LoadAsync(null);

    private void OnOpenLogsClick(object sender, RoutedEventArgs e)
    {
        Directory.CreateDirectory(Vm.LogsDirectory);
        Process.Start(new ProcessStartInfo(Vm.LogsDirectory) { UseShellExecute = true });
    }

    private async void OnReportProblemClick(object sender, RoutedEventArgs e) => await ReportAsync(IssueKind.Bug, null, null);

    private async void OnSuggestFeatureClick(object sender, RoutedEventArgs e) => await ReportAsync(IssueKind.Feature, null, null);

    /// <summary>
    /// Shows what will be shared (redacted), then, when the user agrees,
    /// saves the report .zip (problems only), shows it in Explorer and opens
    /// the new-issue page in the browser with the text filled in.
    /// </summary>
    private async Task ReportAsync(IssueKind kind, string? package, string? crashSummary)
    {
        ReportDraft draft;
        try
        {
            draft = await Vm.PrepareReportAsync(kind, package, crashSummary);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            ShowBar(InfoBarSeverity.Error, Loc.Get("DiagReportFailedTitle"), ex.Message);
            return;
        }

        var body = new StackPanel { Spacing = 12, MaxWidth = 640 };
        body.Children.Add(Ui.Paragraph(Loc.Get(kind == IssueKind.Bug ? "ReportPreviewBugIntro" : "ReportPreviewFeatureIntro")));
        body.Children.Add(PreviewBox(Loc.Get("ReportPreviewIssueHeader"), draft.IssueBody));
        if (kind == IssueKind.Bug)
        {
            body.Children.Add(PreviewBox(Loc.Get("ReportPreviewSummaryHeader"), draft.Summary));
        }

        body.Children.Add(Ui.Paragraph(Loc.Get("ReportPreviewPrivacy"), "CaptionTextBlockStyle"));
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Loc.Get(kind == IssueKind.Bug ? "ReportProblemTitle" : "SuggestFeatureTitle"),
            Content = new ScrollViewer { Content = body, MaxHeight = 520 },
            PrimaryButtonText = Loc.Get(kind == IssueKind.Bug ? "ReportPreviewContinueBug" : "ReportPreviewContinueFeature"),
            CloseButtonText = Loc.Get("DialogCancel"),
            DefaultButton = ContentDialogButton.Primary,
            FlowDirection = App.FlowDirection,
            RequestedTheme = ActualTheme,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary)
        {
            return;
        }

        if (kind == IssueKind.Bug)
        {
            var zip = Path.Combine(Vm.ReportsDirectory, $"{Loc.Get("DiagReportFileName")} {DateTime.Now:yyyy-MM-dd HHmmss}.zip");
            try
            {
                await Vm.SaveReportAsync(zip, draft.Summary);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                ShowBar(InfoBarSeverity.Error, Loc.Get("DiagReportFailedTitle"), ex.Message);
                return;
            }

            // Explorer with the file selected, for dragging it onto the issue.
            Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{zip}\"") { UseShellExecute = false });
            ShowBar(InfoBarSeverity.Success, Loc.Get("ReportOpenedTitle"), Loc.Format("ReportOpenedMessage", zip));
        }

        Process.Start(new ProcessStartInfo(draft.IssueUrl.AbsoluteUri) { UseShellExecute = true });
    }

#if DEBUG
    /// <summary>
    /// Debug builds only, for screenshots: ANDRUNA_MANAGER_DEBUG_REPORT
    /// (<c>bug</c> or <c>feature</c>) opens "Report a problem" or "Suggest a
    /// feature" for the selected app, as its button does.
    /// </summary>
    private async Task DebugReportAsync()
    {
        var kind = Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_DEBUG_REPORT") switch
        {
            "bug" => IssueKind.Bug,
            "feature" => IssueKind.Feature,
            _ => (IssueKind?)null,
        };
        if (kind is { } k)
        {
            await ReportAsync(k, k == IssueKind.Bug ? Vm.SelectedApp?.Package : null, null);
        }
    }
#endif

    private static StackPanel PreviewBox(string header, string text)
    {
        var panel = new StackPanel { Spacing = 4 };
        panel.Children.Add(Ui.Paragraph(header, "BodyStrongTextBlockStyle"));
        // AcceptsReturn before Text: without it a TextBox keeps only the first line.
        panel.Children.Add(new TextBox
        {
            AcceptsReturn = true,
            Text = text,
            IsReadOnly = true,
            TextWrapping = TextWrapping.NoWrap,
            FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Consolas"),
            FontSize = 12,
            MaxHeight = 200,
            FlowDirection = FlowDirection.LeftToRight,
        });
        return panel;
    }

    private void ShowBar(InfoBarSeverity severity, string title, string message, ButtonBase? action = null)
    {
        ReportBar.ActionButton = action;
        ReportBar.Severity = severity;
        ReportBar.Title = title;
        ReportBar.Message = message;
        ReportBar.IsOpen = true;
    }

    private async void OnSaveReportClick(object sender, RoutedEventArgs e)
    {
        var picker = new FileSavePicker
        {
            SuggestedStartLocation = PickerLocationId.Desktop,
            SuggestedFileName = $"{Loc.Get("DiagReportFileName")} {DateTime.Now:yyyy-MM-dd HHmm}",
        };
        picker.FileTypeChoices.Add(Loc.Get("DiagReportFileType"), [".zip"]);
        InitializeWithWindow.Initialize(picker, NativeWindow.Handle(App.MainWindow!));
        var file = await picker.PickSaveFileAsync();
        if (file is null)
        {
            return;
        }

        try
        {
            await Vm.SaveReportAsync(file.Path);
            ShowBar(InfoBarSeverity.Success, Loc.Get("DiagReportSavedTitle"), Loc.Format("DiagReportSavedMessage", file.Path));
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            ShowBar(InfoBarSeverity.Error, Loc.Get("DiagReportFailedTitle"), ex.Message);
        }
    }
}
