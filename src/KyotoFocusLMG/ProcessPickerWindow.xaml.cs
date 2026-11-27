using System.Windows;
using System.Windows.Input;
using KyotoFocusLMG.Services;

namespace KyotoFocusLMG;

public partial class ProcessPickerWindow : Window
{
    private readonly IReadOnlyList<RunningApp> _apps;

    public ProcessPickerWindow()
    {
        InitializeComponent();
        _apps = ForegroundGuard.GetWindowedApps();
        AppList.ItemsSource = _apps;
        if (_apps.Count > 0)
        {
            AppList.SelectedIndex = 0;
        }
    }

    public string SelectedProcess { get; private set; } = string.Empty;

    private void Header_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton == MouseButtonState.Pressed)
        {
            DragMove();
        }
    }

    private void SearchBox_TextChanged(object sender, System.Windows.Controls.TextChangedEventArgs e)
    {
        var query = SearchBox.Text.Trim();
        SearchHint.Visibility = query.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        var filtered = string.IsNullOrWhiteSpace(query)
            ? _apps
            : _apps.Where(app =>
                app.ProcessName.Contains(query, StringComparison.OrdinalIgnoreCase)
                || app.WindowTitle.Contains(query, StringComparison.OrdinalIgnoreCase)).ToList();
        AppList.ItemsSource = filtered;
        if (filtered.Count > 0)
        {
            AppList.SelectedIndex = 0;
        }
    }

    private void Confirm_Click(object sender, RoutedEventArgs e)
    {
        if (AppList.SelectedItem is RunningApp app)
        {
            SelectedProcess = app.ProcessName;
            DialogResult = true;
        }
    }

    private void AppList_MouseDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (AppList.SelectedItem is RunningApp)
        {
            Confirm_Click(sender, e);
        }
    }

    private void Cancel_Click(object sender, RoutedEventArgs e) => DialogResult = false;
}
