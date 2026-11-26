using System.ComponentModel;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using TokyoFocusLMG.Models;
using TokyoFocusLMG.Services;
using TokyoFocusLMG.ViewModels;

namespace TokyoFocusLMG;

public partial class MainWindow : Window
{
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool DestroyIcon(IntPtr handle);

    private readonly MainViewModel _viewModel;
    private readonly FocusEngine _engine;
    private System.Windows.Forms.NotifyIcon? _trayIcon;
    private System.Windows.Forms.ToolStripMenuItem? _desktopMenuItem;
    private DesktopTreeWindow? _desktopTreeWindow;
    private bool _exitRequested;
    private bool _trayHintShown;

    public MainWindow(MainViewModel viewModel, FocusEngine engine)
    {
        InitializeComponent();
        _viewModel = viewModel;
        _engine = engine;
        DataContext = viewModel;

        _viewModel.PropertyChanged += ViewModel_PropertyChanged;
        _viewModel.SessionEnded += ViewModel_SessionEnded;
        _viewModel.DesktopTreeVisibilityChanged += ViewModel_DesktopTreeVisibilityChanged;
        HomePage.ChooseTreeRequested += (_, _) => ShowTreePicker();
        HomePage.NavigationRequested += (_, target) => NavigateTo(target);

        Loaded += MainWindow_Loaded;
        Closing += MainWindow_Closing;
        Closed += MainWindow_Closed;
        InitializeTrayIcon();
    }

    private void MainWindow_Loaded(object sender, RoutedEventArgs e)
    {
        UpdateDesktopTreeWindow();
        UpdateTrayText();
        if (_viewModel.IsActive)
        {
            Dispatcher.BeginInvoke(_viewModel.ResumeActiveSession);
        }
    }

    private void TitleBar_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ClickCount == 2)
        {
            ToggleMaximize();
            return;
        }

        if (e.LeftButton == MouseButtonState.Pressed)
        {
            DragMove();
        }
    }

    private void Minimize_Click(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;

    private void Maximize_Click(object sender, RoutedEventArgs e) => ToggleMaximize();

    private void ToggleMaximize()
    {
        WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
    }

    private void Close_Click(object sender, RoutedEventArgs e) => Close();

    private void Navigation_Checked(object sender, RoutedEventArgs e)
    {
        if (!IsLoaded || sender is not RadioButton { Tag: string page })
        {
            return;
        }

        NavigateTo(page);
    }

    private void NavigateTo(string page)
    {
        HomePage.Visibility = page == "home" ? Visibility.Visible : Visibility.Collapsed;
        GuidePage.Visibility = page == "guide" ? Visibility.Visible : Visibility.Collapsed;
        ForestPage.Visibility = page == "forest" ? Visibility.Visible : Visibility.Collapsed;
        SettingsPage.Visibility = page == "settings" ? Visibility.Visible : Visibility.Collapsed;

        HomeNav.IsChecked = page == "home";
        GuideNav.IsChecked = page == "guide";
        ForestNav.IsChecked = page == "forest";
        SettingsNav.IsChecked = page == "settings";
    }

    private void ShowTreePicker()
    {
        if (_viewModel.IsActive)
        {
            return;
        }

        var picker = new TreePickerWindow(_viewModel, _viewModel.SelectedTree) { Owner = this };
        if (picker.ShowDialog() == true && picker.SelectedTree is not null)
        {
            _viewModel.SetSelectedTree(picker.SelectedTree);
            NavigateTo("home");
        }
    }

    private void DesktopPin_Click(object sender, RoutedEventArgs e) => _viewModel.ToggleDesktopTree();

    private void ViewModel_DesktopTreeVisibilityChanged(object? sender, EventArgs e) => UpdateDesktopTreeWindow();

    private void UpdateDesktopTreeWindow()
    {
        if (_viewModel.IsDesktopTreeVisible)
        {
            if (_desktopTreeWindow is null)
            {
                _desktopTreeWindow = new DesktopTreeWindow(_viewModel);
                _desktopTreeWindow.OpenMainRequested += (_, _) => ShowMainWindow();
                _desktopTreeWindow.UnpinRequested += (_, _) => _viewModel.SetDesktopTreeVisible(false);
                _desktopTreeWindow.Show();
            }
            else
            {
                _desktopTreeWindow.Show();
            }
        }
        else if (_desktopTreeWindow is not null)
        {
            _desktopTreeWindow.Close();
            _desktopTreeWindow = null;
        }

        if (_desktopMenuItem is not null)
        {
            _desktopMenuItem.Checked = _viewModel.IsDesktopTreeVisible;
        }
    }

    private void ViewModel_SessionEnded(object? sender, SessionEndedEventArgs e)
    {
        Dispatcher.BeginInvoke(() =>
        {
            var tree = _viewModel.FindTree(e.TreeId);
            if (IsVisible && WindowState != WindowState.Minimized)
            {
                var window = new OutcomeWindow(e.Record, tree) { Owner = this };
                window.ShowDialog();
            }
            else
            {
                var title = e.Record.Outcome == SessionOutcome.Completed ? "樹成" : "专注中断";
                var message = e.Record.Outcome == SessionOutcome.Completed
                    ? $"{tree?.NameJp ?? "一株树"} 已收入森里。"
                    : e.Record.Reason;
                ShowBalloon(title, message);
            }
        });
    }

    private void ViewModel_PropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(MainViewModel.RemainingText) or nameof(MainViewModel.IsActive))
        {
            UpdateTrayText();
        }

        if (e.PropertyName is nameof(MainViewModel.IsDesktopTreeVisible) && _desktopMenuItem is not null)
        {
            _desktopMenuItem.Checked = _viewModel.IsDesktopTreeVisible;
        }
    }

    private void InitializeTrayIcon()
    {
        var menu = new System.Windows.Forms.ContextMenuStrip();
        menu.Items.Add("打开东京专注轻机枪", null, (_, _) => Dispatcher.Invoke(ShowMainWindow));
        _desktopMenuItem = new System.Windows.Forms.ToolStripMenuItem("显示桌面小树")
        {
            CheckOnClick = true,
            Checked = _viewModel.IsDesktopTreeVisible
        };
        _desktopMenuItem.Click += (_, _) => Dispatcher.Invoke(_viewModel.ToggleDesktopTree);
        menu.Items.Add(_desktopMenuItem);
        menu.Items.Add(new System.Windows.Forms.ToolStripSeparator());
        menu.Items.Add("退出", null, (_, _) => Dispatcher.Invoke(TryExit));

        _trayIcon = new System.Windows.Forms.NotifyIcon
        {
            Icon = LoadTrayIcon(),
            Text = "东京专注轻机枪 · 静候一树",
            Visible = true,
            ContextMenuStrip = menu
        };
        _trayIcon.DoubleClick += (_, _) => Dispatcher.Invoke(ShowMainWindow);
    }

    private static Icon LoadTrayIcon()
    {
        try
        {
            var resource = Application.GetResourceStream(
                new Uri("pack://application:,,,/Assets/Generated/Ui/crest.png", UriKind.Absolute));
            if (resource is not null)
            {
                using var stream = resource.Stream;
                using var source = new Bitmap(stream);
                using var resized = new Bitmap(source, new System.Drawing.Size(32, 32));
                var handle = resized.GetHicon();
                try
                {
                    using var icon = System.Drawing.Icon.FromHandle(handle);
                    return (System.Drawing.Icon)icon.Clone();
                }
                finally
                {
                    DestroyIcon(handle);
                }
            }
        }
        catch
        {
            // Fall back to a stock icon if the generated artwork is unavailable.
        }

        return (System.Drawing.Icon)SystemIcons.Application.Clone();
    }

    private void UpdateTrayText()
    {
        if (_trayIcon is null)
        {
            return;
        }

        _trayIcon.Text = _viewModel.IsActive
            ? $"东京专注轻机枪 · {_viewModel.RemainingText}"
            : "东京专注轻机枪 · 静候一树";
    }

    private void ShowBalloon(string title, string message)
    {
        if (_trayIcon is null)
        {
            return;
        }

        _trayIcon.BalloonTipTitle = title;
        _trayIcon.BalloonTipText = message;
        _trayIcon.BalloonTipIcon = System.Windows.Forms.ToolTipIcon.Info;
        _trayIcon.ShowBalloonTip(4500);
    }

    private void ShowMainWindow()
    {
        ShowInTaskbar = true;
        if (!IsVisible)
        {
            Show();
        }
        if (WindowState == WindowState.Minimized)
        {
            WindowState = WindowState.Normal;
        }
        Activate();
        Topmost = true;
        Topmost = false;
        Focus();
    }

    private void MainWindow_Closing(object? sender, CancelEventArgs e)
    {
        if (_exitRequested)
        {
            return;
        }

        e.Cancel = true;
        Hide();
        if (!_trayHintShown)
        {
            _trayHintShown = true;
            ShowBalloon("东京专注轻机枪仍在运行", _viewModel.IsActive
                ? "窗口已收进托盘，专注计时会继续。"
                : "从托盘图标可以随时打开。");
        }
    }

    private void TryExit()
    {
        if (_engine.IsRunning)
        {
            var result = MessageBox.Show(
                "本次专注还没有完成。退出程序会将它判定为中断，确定退出吗？",
                "东京专注轻机枪",
                MessageBoxButton.YesNo,
                MessageBoxImage.Question);
            if (result != MessageBoxResult.Yes)
            {
                return;
            }
            _engine.InterruptForExit();
        }

        _exitRequested = true;
        _desktopTreeWindow?.Close();
        _desktopTreeWindow = null;
        if (_trayIcon is not null)
        {
            _trayIcon.Visible = false;
            _trayIcon.Dispose();
            _trayIcon = null;
        }
        Close();
        Application.Current.Shutdown();
    }

    private void MainWindow_Closed(object? sender, EventArgs e)
    {
        _trayIcon?.Dispose();
        _trayIcon = null;
    }
}
