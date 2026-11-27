using System.Windows;
using System.Windows.Controls;
using KyotoFocusLMG.Models;
using KyotoFocusLMG.ViewModels;

namespace KyotoFocusLMG.Views;

public partial class GuideView : UserControl
{
    private MainViewModel? _viewModel;

    public GuideView()
    {
        InitializeComponent();
        Loaded += (_, _) => BindTrees();
        DataContextChanged += (_, _) => BindTrees();
    }

    private void BindTrees()
    {
        if (DataContext is not MainViewModel viewModel)
        {
            return;
        }

        _viewModel = viewModel;
        ApplyFilter();
    }

    private void Filter_Checked(object sender, RoutedEventArgs e)
    {
        if (IsLoaded)
        {
            ApplyFilter();
        }
    }

    private void ApplyFilter()
    {
        if (_viewModel is null)
        {
            return;
        }

        var selected = FindSelectedTier();
        var trees = selected < 0
            ? _viewModel.Trees
            : _viewModel.Trees.Where(tree => tree.Tier == selected).ToList();
        TreeList.ItemsSource = trees;
        FilterCount.Text = $"{trees.Count} 株";
    }

    private int FindSelectedTier()
    {
        var panel = FindVisualParent<WrapPanel>(FilterAll);
        if (panel is null)
        {
            return -1;
        }

        var checkedButton = panel.Children.OfType<RadioButton>().FirstOrDefault(button => button.IsChecked == true);
        return checkedButton?.Tag is string tag && int.TryParse(tag, out var tier) ? tier : -1;
    }

    private void TreeCard_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { CommandParameter: TreeSpecies tree } || _viewModel is null)
        {
            return;
        }

        var detail = new TreeDetailWindow(tree, _viewModel, _viewModel.IsIdle)
        {
            Owner = Window.GetWindow(this)
        };
        detail.ShowDialog();
    }

    private static T? FindVisualParent<T>(DependencyObject child) where T : DependencyObject
    {
        var parent = System.Windows.Media.VisualTreeHelper.GetParent(child);
        while (parent is not null)
        {
            if (parent is T typed)
            {
                return typed;
            }
            parent = System.Windows.Media.VisualTreeHelper.GetParent(parent);
        }
        return null;
    }
}
