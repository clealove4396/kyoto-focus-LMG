using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Animation;
using TokyoFocusLMG.ViewModels;

namespace TokyoFocusLMG.Views;

public partial class HomeView : UserControl
{
    private MainViewModel? _viewModel;

    public HomeView()
    {
        InitializeComponent();
        Loaded += HomeView_Loaded;
        Unloaded += HomeView_Unloaded;
        DataContextChanged += (_, _) => AttachViewModel();
        Loaded += (_, _) =>
        {
            if (Resources["TreeSway"] is Storyboard storyboard)
            {
                storyboard.Begin(this, true);
            }
        };
    }

    public event EventHandler? ChooseTreeRequested;
    public event EventHandler<string>? NavigationRequested;

    private void HomeView_Loaded(object sender, RoutedEventArgs e)
    {
        AttachViewModel();
        RefreshMinuteChips();
    }

    private void HomeView_Unloaded(object sender, RoutedEventArgs e)
    {
        if (_viewModel is not null)
        {
            _viewModel.PropertyChanged -= ViewModel_PropertyChanged;
        }
    }

    private void AttachViewModel()
    {
        if (DataContext is not MainViewModel viewModel || ReferenceEquals(_viewModel, viewModel))
        {
            return;
        }

        if (_viewModel is not null)
        {
            _viewModel.PropertyChanged -= ViewModel_PropertyChanged;
        }

        _viewModel = viewModel;
        _viewModel.PropertyChanged += ViewModel_PropertyChanged;
        RefreshMinuteChips();
    }

    private void ViewModel_PropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainViewModel.SelectedMinutes))
        {
            RefreshMinuteChips();
        }
    }

    private void RefreshMinuteChips()
    {
        if (_viewModel is null)
        {
            return;
        }

        SetChipState(Min25, 25);
        SetChipState(Min45, 45);
        SetChipState(Min90, 90);
        SetChipState(Min180, 180);
    }

    private void SetChipState(RadioButton button, int minutes)
    {
        button.IsChecked = _viewModel?.SelectedMinutes == minutes;
    }

    private void MinutePreset_Checked(object sender, RoutedEventArgs e)
    {
        if (!IsLoaded || sender is not RadioButton { Tag: not null } button || !int.TryParse(button.Tag.ToString(), out var minutes))
        {
            return;
        }

        if (_viewModel is not null)
        {
            _viewModel.SelectedMinutes = minutes;
        }
    }

    private void DurationSlider_ValueChanged(object sender, RoutedPropertyChangedEventArgs<double> e)
    {
        if (!IsLoaded || _viewModel is null)
        {
            return;
        }

        var minutes = (int)Math.Round(e.NewValue);
        if (minutes != _viewModel.SelectedMinutes)
        {
            _viewModel.SelectedMinutes = minutes;
        }
    }

    private void ChooseTree_Click(object sender, RoutedEventArgs e) => ChooseTreeRequested?.Invoke(this, EventArgs.Empty);

    private void Guide_Click(object sender, RoutedEventArgs e) => NavigationRequested?.Invoke(this, "guide");

    private void ManageBlacklist_Click(object sender, RoutedEventArgs e) => NavigationRequested?.Invoke(this, "settings");

    private void Start_Click(object sender, RoutedEventArgs e)
    {
        GoalTextBox.GetBindingExpression(TextBox.TextProperty)?.UpdateSource();
        if (_viewModel?.StartSession() == false)
        {
            MessageBox.Show("当前目标时长还不满足这株树的要求。", "东京专注轻机枪", MessageBoxButton.OK, MessageBoxImage.Information);
        }
    }

    private void Abandon_Click(object sender, RoutedEventArgs e)
    {
        if (MessageBox.Show("结束本次专注？当前树不会进入森林。", "东京专注轻机枪", MessageBoxButton.YesNo, MessageBoxImage.Question) == MessageBoxResult.Yes)
        {
            _viewModel?.AbandonSession();
        }
    }

    private void Pin_Click(object sender, RoutedEventArgs e) => _viewModel?.ToggleDesktopTree();

    private void DismissNotice_Click(object sender, RoutedEventArgs e) => _viewModel?.ClearInterruptionNotice();
}
