using Andruna.Manager.Core.Settings;
using Andruna.Manager.Core.ViewModels;
using Andruna.Manager.Localization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Andruna.Manager.Pages;

public sealed partial class SettingsPage : Page
{
    private CancellationTokenSource? _watch;
    private Window? _watchedWindow;

    public SettingsPage()
    {
        Vm = new SettingsViewModel(
            App.SettingsStore,
            App.SettingsStore.Load(),
            App.StartupSettings.Language,
            App.Identity,
            App.Service,
            Loc.Strings,
            new WindowSizeStore(App.Paths.System),
            new CameraSettingsStore(App.Paths.System));
        Vm.ThemeChanged += (_, theme) => App.MainWindow?.ApplyTheme(theme);
        InitializeComponent();

        // The service state stays current while the page is shown, and only then.
        Loaded += (_, _) => StartWatch();
        Unloaded += (_, _) => StopWatch();
    }

    public SettingsViewModel Vm { get; }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        StopWatch();
        base.OnNavigatedFrom(e);
    }

    private async void StartWatch()
    {
        StopWatch();
        var watch = new CancellationTokenSource();
        _watch = watch;

        // A closed window does not always unload its page; without this the
        // probes would keep sysd running after the window is gone.
        _watchedWindow = App.MainWindow;
        if (_watchedWindow is not null)
        {
            _watchedWindow.Closed += OnWindowClosed;
        }

        try
        {
            await Vm.WatchServiceAsync(SettingsViewModel.ServiceWatchInterval, watch.Token);
        }
        finally
        {
            watch.Dispose();
        }
    }

    private void StopWatch()
    {
        if (_watchedWindow is not null)
        {
            _watchedWindow.Closed -= OnWindowClosed;
            _watchedWindow = null;
        }

        _watch?.Cancel();
        _watch = null;
    }

    private void OnWindowClosed(object sender, WindowEventArgs args) => StopWatch();

    private void OnRestartClick(object sender, RoutedEventArgs e) => App.Restart();

    private void OnNoticesClick(object sender, RoutedEventArgs e) => Frame.Navigate(typeof(NoticesPage));

    private void OnTermsClick(object sender, RoutedEventArgs e) => Frame.Navigate(
        typeof(NoticesPage),
        new TextDocument(Core.ViewModels.NoticesViewModel.TermsFile(AppContext.BaseDirectory, App.Language), "TermsTitle"));
}
