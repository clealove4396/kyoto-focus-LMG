using System.Windows;
using System.Windows.Input;
using TokyoFocusLMG.Models;
using TokyoFocusLMG.ViewModels;

namespace TokyoFocusLMG.Views;

public partial class TreeDetailWindow : Window
{
    private readonly MainViewModel _viewModel;
    private readonly TreeSpecies _tree;

    public TreeDetailWindow(TreeSpecies tree, MainViewModel viewModel, bool canSelect)
    {
        InitializeComponent();
        _tree = tree;
        _viewModel = viewModel;
        DataContext = tree;
        SelectButton.IsEnabled = canSelect;
        BusyHint.Visibility = canSelect ? Visibility.Collapsed : Visibility.Visible;
    }

    private void Header_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton == MouseButtonState.Pressed)
        {
            DragMove();
        }
    }

    private void Select_Click(object sender, RoutedEventArgs e)
    {
        _viewModel.SetSelectedTree(_tree);
        DialogResult = true;
    }

    private void Close_Click(object sender, RoutedEventArgs e) => DialogResult = false;
}
