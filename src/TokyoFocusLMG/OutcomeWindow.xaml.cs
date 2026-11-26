using System.Windows;
using System.Windows.Input;
using TokyoFocusLMG.Models;

namespace TokyoFocusLMG;

public partial class OutcomeWindow : Window
{
    public OutcomeWindow(FocusRecord record, TreeSpecies? tree)
    {
        InitializeComponent();
        TreeName.Text = tree?.NameJp ?? "未知の木";
        GoalTitle.Text = string.IsNullOrWhiteSpace(record.GoalTitle) ? "一段安静的时间" : record.GoalTitle;
        DurationText.Text = record.ElapsedSeconds < 60
            ? $"{record.ElapsedSeconds} 秒"
            : $"{record.ElapsedMinutes} 分";
        TargetText.Text = $"目标 {record.TargetMinutes} 分";
        TreeImage.Source = tree is null ? null : new System.Windows.Media.Imaging.BitmapImage(new Uri(tree.ImageUri));

        switch (record.Outcome)
        {
            case SessionOutcome.Completed:
                EyebrowText.Text = "A TREE HAS GROWN";
                ResultKanji.Text = "樹 成";
                ResultSubtitle.Text = "这一段时间，长成了一株树。";
                PrimaryButton.Content = "收下此樹";
                break;
            case SessionOutcome.Interrupted:
                EyebrowText.Text = "THE QUIET WAS BROKEN";
                ResultKanji.Text = "中 断";
                ResultSubtitle.Text = "这一株没有长成，但时间仍然留下了痕迹。";
                PrimaryButton.Content = "知道了";
                ReasonPanel.Visibility = Visibility.Visible;
                ReasonText.Text = record.Reason;
                TreeImage.Opacity = 0.58;
                MoodImage.Visibility = Visibility.Visible;
                break;
            default:
                EyebrowText.Text = "A CHOICE TO STOP";
                ResultKanji.Text = "舍 去";
                ResultSubtitle.Text = "你主动结束了这次专注。";
                PrimaryButton.Content = "知道了";
                ReasonPanel.Visibility = Visibility.Visible;
                ReasonText.Text = record.Reason;
                TreeImage.Opacity = 0.5;
                break;
        }
    }

    private void Header_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton == MouseButtonState.Pressed)
        {
            DragMove();
        }
    }

    private void Close_Click(object sender, RoutedEventArgs e) => DialogResult = true;
}
