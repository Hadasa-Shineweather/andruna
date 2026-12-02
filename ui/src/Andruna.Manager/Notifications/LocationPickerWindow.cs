using System.Text.Json;
using Andruna.Manager.Core.Location;
using Andruna.Manager.Core.Sysd;
using Andruna.Manager.Localization;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.Web.WebView2.Core;
using Windows.Graphics;
using Windows.System;

namespace Andruna.Manager.Notifications;

/// <summary>
/// Choosing a location by hand (ADR 0136), for the location permission
/// dialog and the app page: a search of the offline city list
/// (Assets/places.tsv) and, only when the user opens it, a detailed map
/// (Leaflet in a WebView2, OpenStreetMap's tiles) where a click picks a
/// point. The result is the location and whether it is for all apps.
/// </summary>
internal sealed class LocationPickerWindow : Window
{
    private const int Width = 520;
    private static readonly Lazy<PlaceIndex> Places = new(() =>
        PlaceIndex.Load(Path.Combine(AppContext.BaseDirectory, "Assets", "places.tsv")));

    private readonly Action<ManualLocation?, bool> _done;
    private readonly ListView _results = new() { Height = 220, SelectionMode = ListViewSelectionMode.Single };
    private readonly TextBlock _chosen = new() { TextWrapping = TextWrapping.Wrap };
    private readonly Button _use;
    private readonly RadioButton? _allApps;
    private readonly Grid _mapArea = new() { Height = 320, Visibility = Visibility.Collapsed };
    private ManualLocation? _choice;
    private bool _answered;

    /// <param name="appLabel">The app the location is for; null when the scope is fixed by <paramref name="allAppsOnly"/>.</param>
    /// <param name="allAppsOnly">Whether the location is for all apps, when <paramref name="appLabel"/> is null.</param>
    /// <param name="done">The chosen location (null: cancelled) and whether it is for all apps.</param>
    public LocationPickerWindow(string? appLabel, bool allAppsOnly, Action<ManualLocation?, bool> done)
    {
        _done = done;
        Title = Loc.Get("LocationPickerTitle");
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
        }

        var root = new StackPanel
        {
            Padding = new Thickness(24, 20, 24, 24),
            Spacing = 12,
            FlowDirection = App.FlowDirection,
            RequestedTheme = DialogTheme.Current,
        };
        root.Children.Add(new TextBlock
        {
            Text = Loc.Get("LocationPickerTitle"),
            Style = (Style)Application.Current.Resources["SubtitleTextBlockStyle"],
        });
        root.Children.Add(new TextBlock { Text = Loc.Get("LocationPickerIntro"), TextWrapping = TextWrapping.Wrap, Opacity = 0.8 });

        var search = new TextBox { PlaceholderText = Loc.Get("LocationPickerSearch") };
        AutomationName(search, Loc.Get("LocationPickerSearch"));
        search.TextChanged += (_, _) => Search(search.Text);
        root.Children.Add(search);
        _results.SelectionChanged += (_, _) =>
        {
            if (_results.SelectedItem is ListViewItem { Tag: Place place })
            {
                Choose(place.ToLocation(App.IsRightToLeft));
            }
        };
        root.Children.Add(_results);

        var mapButton = new Button { Content = Loc.Get("LocationPickerMap") };
        var mapNote = new TextBlock
        {
            Text = Loc.Get("LocationPickerMapNote"),
            TextWrapping = TextWrapping.Wrap,
            Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
            Opacity = 0.8,
        };
        mapButton.Click += async (_, _) =>
        {
            mapButton.IsEnabled = false;
            await OpenMapAsync();
        };
        root.Children.Add(mapButton);
        root.Children.Add(mapNote);
        root.Children.Add(_mapArea);
        root.Children.Add(_chosen);

        if (appLabel is not null)
        {
            var thisApp = new RadioButton { Content = Loc.Format("LocationPickerForThisApp", appLabel), IsChecked = true, GroupName = "scope" };
            _allApps = new RadioButton { Content = Loc.Get("LocationPickerForAllApps"), GroupName = "scope" };
            root.Children.Add(thisApp);
            root.Children.Add(_allApps);
        }

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Right };
        _use = new Button { Content = Loc.Get("LocationPickerUse"), IsEnabled = false, Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        _use.Click += (_, _) => Answer(_choice, _allApps?.IsChecked == true || (appLabel is null && allAppsOnly));
        var cancel = new Button { Content = Loc.Get("DialogCancel") };
        cancel.Click += (_, _) => Answer(null, false);
        buttons.Children.Add(_use);
        buttons.Children.Add(cancel);
        root.Children.Add(buttons);

        var escape = new KeyboardAccelerator { Key = VirtualKey.Escape };
        escape.Invoked += (_, e) =>
        {
            e.Handled = true;
            Answer(null, false);
        };
        root.KeyboardAccelerators.Add(escape);

        Content = new ScrollViewer { Content = root };
        Closed += (_, _) => Answer(null, false);
        var scale = NativeWindow.GetScale(this);
        NativeWindow.CenterOverForeground(this, (int)(Width * scale), (int)(620 * scale));
        Activated += (_, _) => search.Focus(FocusState.Programmatic);
#if DEBUG
        if (!string.IsNullOrEmpty(Environment.GetEnvironmentVariable("ANDRUNA_MANAGER_SNAPSHOT_PICKER")))
        {
            search.Text = App.IsRightToLeft ? "חיפה" : "Haifa";
            Search(search.Text);
            if (_results.Items.Count > 0)
            {
                _results.SelectedIndex = 0;
            }

            DebugSnapshot.ScheduleIfRequested(root, "ANDRUNA_MANAGER_SNAPSHOT_PICKER");
        }
#endif
    }

    private static void AutomationName(DependencyObject o, string name) =>
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(o, name);

    private void Search(string query)
    {
        _results.Items.Clear();
        var found = Places.Value.Search(query);
        foreach (var p in found)
        {
            var text = new StackPanel();
            text.Children.Add(new TextBlock { Text = p.Label(App.IsRightToLeft) });
            if (p.Region.Length > 0)
            {
                text.Children.Add(new TextBlock
                {
                    Text = p.Region,
                    Opacity = 0.7,
                    Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
                });
            }

            _results.Items.Add(new ListViewItem { Content = text, Tag = p });
        }

        if (found.Count == 0 && query.Trim().Length > 0)
        {
            _results.Items.Add(new ListViewItem { Content = Loc.Get("LocationPickerNoResults"), IsEnabled = false });
        }
    }

    private void Choose(ManualLocation l)
    {
        _choice = l;
        _chosen.Text = LocationText.Describe(l, Loc.Strings);
        _use.IsEnabled = true;
    }

    /// <summary>
    /// The detailed map: Leaflet from the manager's own files (a virtual host
    /// in the WebView2), OpenStreetMap's tiles from the network, with
    /// Andruna's user agent. Links in the map open in the default browser.
    /// </summary>
    private async Task OpenMapAsync()
    {
        _mapArea.Visibility = Visibility.Visible;
        AppWindow.Resize(new SizeInt32(AppWindow.Size.Width, (int)(AppWindow.Size.Height + (320 * NativeWindow.GetScale(this)))));
        var web = new WebView2();
        _mapArea.Children.Add(web);
        try
        {
            var data = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Andruna", "cache", "map-webview");
            var env = await CoreWebView2Environment.CreateWithOptionsAsync(null, data, new CoreWebView2EnvironmentOptions());
            await web.EnsureCoreWebView2Async(env);
            var core = web.CoreWebView2;
            core.Settings.UserAgent = $"Andruna/{typeof(App).Assembly.GetName().Version} (location picker)";
            core.Settings.AreDevToolsEnabled = false;
            core.Settings.AreDefaultContextMenusEnabled = false;
            core.Settings.IsStatusBarEnabled = false;
            core.SetVirtualHostNameToFolderMapping(
                "andruna-map.invalid", Path.Combine(AppContext.BaseDirectory, "Assets", "map"), CoreWebView2HostResourceAccessKind.Deny);
            core.NewWindowRequested += (_, e) =>
            {
                e.Handled = true;
                OpenExternal(e.Uri);
            };
            core.NavigationStarting += (_, e) =>
            {
                if (!e.Uri.StartsWith("https://andruna-map.invalid/", StringComparison.Ordinal))
                {
                    e.Cancel = true;
                    OpenExternal(e.Uri);
                }
            };
            core.WebMessageReceived += (_, e) => OnMapClick(e.WebMessageAsJson);
            var start = _choice;
            var query = start is null
                ? "z=2"
                : FormattableString.Invariant($"lat={start.Latitude}&lon={start.Longitude}&z=11");
            core.Navigate("https://andruna-map.invalid/map.html?" + query);
        }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or FileNotFoundException or InvalidOperationException)
        {
            _mapArea.Children.Clear();
            _mapArea.Children.Add(new TextBlock { Text = Loc.Format("LocationPickerMapUnavailable", e.Message), TextWrapping = TextWrapping.Wrap });
        }
    }

    private static void OpenExternal(string uri)
    {
        if (Uri.TryCreate(uri, UriKind.Absolute, out var u) && u.Scheme == Uri.UriSchemeHttps)
        {
            _ = Launcher.LaunchUriAsync(u);
        }
    }

    private void OnMapClick(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            var r = doc.RootElement;
            var lat = r.GetProperty("lat").GetDouble();
            var lon = r.GetProperty("lon").GetDouble();
            var acc = (uint)Math.Clamp(r.GetProperty("accuracy").GetDouble(), 1, ManualLocation.MaxAccuracyM);
            if (ManualLocation.FromDegrees(lat, lon, acc, LocationText.MapPoint(lat, lon, Loc.Strings)) is { } l)
            {
                Choose(l);
            }
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException or FormatException)
        {
            // Not a click of the map page: ignored.
        }
    }

    private void Answer(ManualLocation? l, bool allApps)
    {
        if (_answered)
        {
            return;
        }

        _answered = true;
        _done(l, allApps);
        Close();
    }
}
