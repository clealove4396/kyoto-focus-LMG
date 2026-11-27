using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using KyotoFocusLMG.Services;
using KyotoFocusLMG.ViewModels;

namespace KyotoFocusLMG.Views;

public partial class SettingsView : UserControl
{
    public SettingsView()
    {
        InitializeComponent();
        Loaded += (_, _) => RefreshIdleOptions();
        DataContextChanged += (_, _) => RefreshIdleOptions();
    }

    private MainViewModel? ViewModel => DataContext as MainViewModel;

    private void RefreshIdleOptions()
    {
        if (ViewModel is null)
        {
            return;
        }

        foreach (var option in IdleOptions.Children.OfType<RadioButton>())
        {
            option.IsChecked = int.TryParse(option.Tag?.ToString(), out var minutes)
                && minutes == ViewModel.IdleInterruptMinutes;
        }
    }

    private void BlacklistToggle_Click(object sender, RoutedEventArgs e)
    {
        if (ViewModel is not null && sender is CheckBox box)
        {
            ViewModel.SetBlacklistEnabled(box.IsChecked == true);
        }
    }

    private void AddBlacklist_Click(object sender, RoutedEventArgs e) => AddBlacklist();

    private void BlacklistInput_KeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Enter)
        {
            AddBlacklist();
            e.Handled = true;
        }
    }

    private void AddBlacklist()
    {
        if (ViewModel is null)
        {
            return;
        }

        if (ViewModel.TryAddBlacklist(BlacklistInput.Text, out var error))
        {
            BlacklistInput.Clear();
            BlacklistError.Text = string.Empty;
        }
        else
        {
            BlacklistError.Text = error;
        }
    }

    private void RemoveBlacklist_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { CommandParameter: string process })
        {
            ViewModel?.RemoveBlacklist(process);
        }
    }

    private void PickProcess_Click(object sender, RoutedEventArgs e)
    {
        var picker = new ProcessPickerWindow
        {
            Owner = Window.GetWindow(this)
        };
        if (picker.ShowDialog() == true && !string.IsNullOrWhiteSpace(picker.SelectedProcess))
        {
            BlacklistInput.Text = picker.SelectedProcess;
            AddBlacklist();
        }
    }

    private void IdleOption_Checked(object sender, RoutedEventArgs e)
    {
        if (!IsLoaded || ViewModel is null || sender is not RadioButton { Tag: not null } radio)
        {
            return;
        }

        if (int.TryParse(radio.Tag.ToString(), out var minutes))
        {
            ViewModel.SetIdleInterruptMinutes(minutes);
        }
    }

    private void DesktopToggle_Click(object sender, RoutedEventArgs e)
    {
        if (ViewModel is not null && sender is CheckBox box)
        {
            ViewModel.SetDesktopTreeVisible(box.IsChecked == true);
        }
    }

    private void DesktopTopmostToggle_Click(object sender, RoutedEventArgs e)
    {
        if (ViewModel is not null && sender is CheckBox box)
        {
            ViewModel.SetDesktopTreeTopmost(box.IsChecked == true);
        }
    }

    private void OpenData_Click(object sender, RoutedEventArgs e)
    {
        if (ViewModel is null || !Directory.Exists(ViewModel.DataDirectory))
        {
            return;
        }

        Process.Start(new ProcessStartInfo
        {
            FileName = ViewModel.DataDirectory,
            UseShellExecute = true
        });
    }
}
