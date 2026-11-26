using System.ComponentModel;
using System.Windows;
using System.Windows.Input;
using TokyoFocusLMG.ViewModels;

namespace TokyoFocusLMG;

public partial class DesktopTreeWindow : Window
{
    private readonly MainViewModel _viewModel;
    private bool _restoringPosition;

    public DesktopTreeWindow(MainViewModel viewModel)
    {
        InitializeComponent();
        _viewModel = viewModel;
        DataContext = viewModel;
        Topmost = viewModel.DesktopTreeTopmost;
        TopmostMenuItem.IsChecked = viewModel.DesktopTreeTopmost;
        RestorePosition();
        _viewModel.PropertyChanged += ViewModel_PropertyChanged;
        LocationChanged += DesktopTreeWindow_LocationChanged;
        Closed += (_, _) => _viewModel.PropertyChanged -= ViewModel_PropertyChanged;
    }

    public event EventHandler? OpenMainRequested;
    public event EventHandler? UnpinRequested;

    private void RestorePosition()
    {
        _restoringPosition = true;
        var left = _viewModel.Settings.DesktopTreeLeft;
        var top = _viewModel.Settings.DesktopTreeTop;
        if (double.IsNaN(left) || double.IsNaN(top)
            || left < SystemParameters.VirtualScreenLeft
            || top < SystemParameters.VirtualScreenTop
            || left > SystemParameters.VirtualScreenLeft + SystemParameters.VirtualScreenWidth - 80
            || top > SystemParameters.VirtualScreenTop + SystemParameters.VirtualScreenHeight - 80)
        {
            left = SystemParameters.WorkArea.Right - Width - 28;
            top = SystemParameters.WorkArea.Bottom - Height - 28;
        }
        Left = left;
        Top = top;
        _restoringPosition = false;
    }

    private void Root_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ClickCount == 2)
        {
            OpenMainRequested?.Invoke(this, EventArgs.Empty);
            return;
        }

        if (e.LeftButton == MouseButtonState.Pressed)
        {
            DragMove();
        }
    }

    private void OpenMain_Click(object sender, RoutedEventArgs e) => OpenMainRequested?.Invoke(this, EventArgs.Empty);

    private void Unpin_Click(object sender, RoutedEventArgs e) => UnpinRequested?.Invoke(this, EventArgs.Empty);

    private void Topmost_Click(object sender, RoutedEventArgs e)
    {
        var value = TopmostMenuItem.IsChecked;
        _viewModel.SetDesktopTreeTopmost(value);
        Topmost = value;
    }

    private void ViewModel_PropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainViewModel.DesktopTreeTopmost))
        {
            Topmost = _viewModel.DesktopTreeTopmost;
            TopmostMenuItem.IsChecked = Topmost;
        }
    }

    private void DesktopTreeWindow_LocationChanged(object? sender, EventArgs e)
    {
        if (!_restoringPosition)
        {
            _viewModel.SaveDesktopTreePosition(Left, Top);
        }
    }
}
