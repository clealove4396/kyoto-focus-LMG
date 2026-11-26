using System.Windows;
using System.Windows.Input;
using TokyoFocusLMG.Models;
using TokyoFocusLMG.ViewModels;

namespace TokyoFocusLMG;

public partial class TreePickerWindow : Window
{
    private readonly IReadOnlyList<TreeSpecies> _allTrees;

    public TreePickerWindow(MainViewModel viewModel, TreeSpecies current)
    {
        InitializeComponent();
        _allTrees = viewModel.Trees;
        TreeList.ItemsSource = _allTrees;
        TreeList.SelectedItem = current;
        TreeList.ScrollIntoView(current);
        SearchBox.Text = string.Empty;
        UpdateSearchUi();
    }

    public TreeSpecies? SelectedTree { get; private set; }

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
        var selected = TreeList.SelectedItem as TreeSpecies;
        var filtered = string.IsNullOrWhiteSpace(query)
            ? _allTrees
            : _allTrees.Where(tree =>
                tree.NameJp.Contains(query, StringComparison.OrdinalIgnoreCase)
                || tree.NameZh.Contains(query, StringComparison.OrdinalIgnoreCase)
                || tree.Kana.Contains(query, StringComparison.OrdinalIgnoreCase)
                || tree.Scientific.Contains(query, StringComparison.OrdinalIgnoreCase)
                || tree.Habitat.Contains(query, StringComparison.OrdinalIgnoreCase)
                || tree.TierLabel.Contains(query, StringComparison.OrdinalIgnoreCase)).ToList();

        TreeList.ItemsSource = filtered;
        ResultCount.Text = $"{filtered.Count} 株";
        if (selected is not null && filtered.Contains(selected))
        {
            TreeList.SelectedItem = selected;
        }
        else if (filtered.Count > 0)
        {
            TreeList.SelectedIndex = 0;
        }
    }

    private void UpdateSearchUi()
    {
        SearchHint.Visibility = string.IsNullOrEmpty(SearchBox.Text) ? Visibility.Visible : Visibility.Collapsed;
        ResultCount.Text = $"{_allTrees.Count} 株";
    }

    private void Confirm_Click(object sender, RoutedEventArgs e)
    {
        if (TreeList.SelectedItem is not TreeSpecies tree)
        {
            return;
        }

        SelectedTree = tree;
        DialogResult = true;
    }

    private void TreeList_MouseDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (TreeList.SelectedItem is TreeSpecies)
        {
            Confirm_Click(sender, e);
        }
    }

    private void Cancel_Click(object sender, RoutedEventArgs e) => DialogResult = false;
}
