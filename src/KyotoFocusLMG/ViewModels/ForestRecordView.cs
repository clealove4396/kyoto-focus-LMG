using KyotoFocusLMG.Models;

namespace KyotoFocusLMG.ViewModels;

public sealed class ForestRecordView
{
    public ForestRecordView(FocusRecord record, TreeSpecies? tree)
    {
        Record = record;
        Tree = tree;
    }

    public FocusRecord Record { get; }
    public TreeSpecies? Tree { get; }
    public string TreeName => Tree?.NameJp ?? "未知の木";
    public string TreeChinese => Tree?.NameZh ?? "未知树木";
    public string ImageUri => Tree?.ImageUri ?? string.Empty;
    public string TierLabel => Tree?.TierLabel ?? "常木";
    public string Accent => Tree?.Accent ?? "#6C7564";
    public string GoalTitle => string.IsNullOrWhiteSpace(Record.GoalTitle) ? "一段安静的时间" : Record.GoalTitle;
    public string DateText => Record.EndedUtc.ToLocalTime().ToString("MM.dd");
    public string YearText => Record.EndedUtc.ToLocalTime().ToString("yyyy");
    public string TimeText => Record.EndedUtc.ToLocalTime().ToString("HH:mm");
    public string MinutesText => Record.ElapsedSeconds < 60
        ? $"{Record.ElapsedSeconds} 秒"
        : $"{Record.ElapsedMinutes} 分";
    public string TargetText => $"目标 {Record.TargetMinutes} 分";
    public string OutcomeLabel => Record.Outcome switch
    {
        SessionOutcome.Completed => "成树",
        SessionOutcome.Interrupted => "中断",
        SessionOutcome.Abandoned => "舍去",
        _ => "记录"
    };
    public string OutcomeBrush => Record.Outcome switch
    {
        SessionOutcome.Completed => "#55735B",
        SessionOutcome.Interrupted => "#B14C39",
        SessionOutcome.Abandoned => "#8A8274",
        _ => "#8A8274"
    };
    public string DetailText => Record.Outcome == SessionOutcome.Completed
        ? "这一株已收进森里。"
        : Record.Reason;
}
