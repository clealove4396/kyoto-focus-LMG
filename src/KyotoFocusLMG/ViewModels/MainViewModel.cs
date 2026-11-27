using System.Collections.ObjectModel;
using System.IO;
using System.Windows;
using KyotoFocusLMG.Models;
using KyotoFocusLMG.Services;

namespace KyotoFocusLMG.ViewModels;

public sealed class MainViewModel : ObservableObject
{
    private readonly StateStore _store;
    private readonly AppState _state;
    private readonly FocusEngine _engine;
    private readonly Dictionary<string, TreeSpecies> _treeMap;
    private TreeSpecies _selectedTree;
    private int _selectedMinutes;
    private string _goalTitle;
    private int _elapsedSeconds;
    private int _remainingSeconds;
    private double _progress;
    private string _lastInterruption = string.Empty;

    public MainViewModel(StateStore store, AppState state, IReadOnlyList<TreeSpecies> trees, FocusEngine engine)
    {
        _store = store;
        _state = state;
        _engine = engine;
        Trees = trees;
        _treeMap = trees.ToDictionary(tree => tree.Id, StringComparer.OrdinalIgnoreCase);

        _selectedTree = _treeMap.GetValueOrDefault(state.Settings.SelectedTreeId) ?? trees[0];
        _selectedMinutes = Math.Clamp(state.Settings.SelectedMinutes, 5, 480);
        _goalTitle = state.Settings.GoalTitle;

        foreach (var entry in state.Settings.Blacklist.OrderBy(value => value, StringComparer.OrdinalIgnoreCase))
        {
            Blacklist.Add(entry);
        }

        History = new ObservableCollection<ForestRecordView>();
        RebuildHistory();

        _engine.Tick += Engine_Tick;
        _engine.Ended += Engine_Ended;
    }

    public event EventHandler<SessionEndedEventArgs>? SessionEnded;
    public event EventHandler? DesktopTreeVisibilityChanged;

    public IReadOnlyList<TreeSpecies> Trees { get; }
    public ObservableCollection<string> Blacklist { get; } = new();
    public ObservableCollection<ForestRecordView> History { get; }
    public string DataDirectory => _store.DataDirectory;
    public AppSettings Settings => _state.Settings;

    public TreeSpecies SelectedTree
    {
        get => _selectedTree;
        private set
        {
            if (SetProperty(ref _selectedTree, value))
            {
                OnPropertyChanged(nameof(DisplayTree));
                OnPropertyChanged(nameof(TargetValidationText));
                OnPropertyChanged(nameof(CanStart));
                OnPropertyChanged(nameof(SelectedTreeLabel));
            }
        }
    }

    public TreeSpecies DisplayTree => GetActiveTree() ?? SelectedTree;

    public string SelectedTreeLabel => $"{SelectedTree.TierLabel} · {SelectedTree.NameJp}";

    public int SelectedMinutes
    {
        get => _selectedMinutes;
        set
        {
            var clamped = Math.Clamp(value, 5, 480);
            if (SetProperty(ref _selectedMinutes, clamped))
            {
                _state.Settings.SelectedMinutes = clamped;
                _store.TrySave(_state);
                if (!IsActive)
                {
                    ResetIdlePreview();
                }
                OnPropertyChanged(nameof(TargetValidationText));
                OnPropertyChanged(nameof(CanStart));
                OnPropertyChanged(nameof(TargetMinutesLabel));
            }
        }
    }

    public string GoalTitle
    {
        get => _goalTitle;
        set
        {
            if (SetProperty(ref _goalTitle, value))
            {
                _state.Settings.GoalTitle = value;
                _store.TrySave(_state);
            }
        }
    }

    public bool IsActive => _engine.ActiveSession is not null;
    public bool IsIdle => !IsActive;
    public bool CanStart => IsIdle && SelectedMinutes >= SelectedTree.MinimumMinutes;
    public string TargetValidationText => SelectedMinutes >= SelectedTree.MinimumMinutes
        ? $"{SelectedTree.TierJapanese}，目标达到 {SelectedTree.MinimumMinutes} 分钟即可培育。"
        : $"{SelectedTree.NameJp}属于{SelectedTree.TierLabel}，目标至少需要 {SelectedTree.MinimumMinutes} 分钟。";

    public int TargetMinutes => _engine.ActiveSession?.TargetMinutes ?? SelectedMinutes;
    public string TargetMinutesLabel => $"{TargetMinutes} 分钟目标";
    public string ActiveGoalTitle => _engine.ActiveSession?.GoalTitle ?? "一段安静的时间";
    public string SessionTreeName => DisplayTree.NameJp;
    public string SessionTreeChinese => DisplayTree.NameZh;
    public string SessionTreeTier => DisplayTree.TierLabel;
    public string SessionTreeAccent => DisplayTree.Accent;
    public string SessionTreeImage
    {
        get
        {
            var tree = DisplayTree;
            if (Progress >= 0.78)
            {
                return tree.ImageUri;
            }
            if (Progress >= 0.38)
            {
                return tree.MediumImageUri;
            }
            return tree.SaplingImageUri;
        }
    }

    public int ElapsedSeconds
    {
        get => _elapsedSeconds;
        private set => SetProperty(ref _elapsedSeconds, value);
    }

    public int RemainingSeconds
    {
        get => _remainingSeconds;
        private set
        {
            if (SetProperty(ref _remainingSeconds, value))
            {
                OnPropertyChanged(nameof(RemainingText));
                OnPropertyChanged(nameof(ElapsedText));
            }
        }
    }

    public double Progress
    {
        get => _progress;
        private set
        {
            if (SetProperty(ref _progress, value))
            {
                OnPropertyChanged(nameof(ProgressPercentText));
                OnPropertyChanged(nameof(TreeScale));
                OnPropertyChanged(nameof(StageLabel));
                OnPropertyChanged(nameof(StageJapanese));
                OnPropertyChanged(nameof(SessionTreeImage));
            }
        }
    }

    public string RemainingText => FormatSeconds(RemainingSeconds);
    public string ElapsedText => FormatSeconds(ElapsedSeconds);
    public string ProgressPercentText => $"{Math.Round(Progress * 100):0}%";
    public double TreeScale => IsActive ? 0.94 + 0.06 * Progress : (Progress >= 0.99 ? 1.0 : 0.94);

    public string StageLabel => Progress switch
    {
        < 0.38 => "树苗",
        < 0.78 => "中树",
        _ => "成树"
    };

    public string StageJapanese => Progress switch
    {
        < 0.38 => "若木",
        < 0.78 => "中木",
        _ => "成樹"
    };

    public string TodayLabel
    {
        get
        {
            var now = DateTime.Now;
            var week = new[] { "日", "月", "火", "水", "木", "金", "土" }[(int)now.DayOfWeek];
            return $"{now:MM月dd日}  ·  {week}";
        }
    }

    public int CompletedCount => _state.Records.Count(record => record.Outcome == SessionOutcome.Completed);
    public int CompletedMinutes => _state.Records
        .Where(record => record.Outcome == SessionOutcome.Completed)
        .Sum(record => record.ElapsedSeconds) / 60;
    public int TotalFocusMinutes => _state.Records.Sum(record => record.ElapsedSeconds) / 60;
    public int CollectedTreeCount => _state.Records
        .Where(record => record.Outcome == SessionOutcome.Completed)
        .Select(record => record.TreeId)
        .Distinct(StringComparer.OrdinalIgnoreCase)
        .Count();
    public int TodayMinutes => _state.Records
        .Where(record => record.EndedUtc.ToLocalTime().Date == DateTime.Today)
        .Sum(record => record.ElapsedSeconds) / 60;
    public string CollectionProgressText => $"{CollectedTreeCount} / {Trees.Count}";
    public int TreeTotal => Trees.Count;
    public bool HasHistory => History.Count > 0;
    public string BlacklistSummary => !_state.Settings.BlacklistEnabled
        ? "黑名单检查已关闭"
        : Blacklist.Count == 0
            ? "尚未添加需要避开的程序"
            : $"专注时会检查 {Blacklist.Count} 个前台应用";

    public bool IsDesktopTreeVisible => _state.Settings.ShowDesktopTree;
    public string DesktopPinButtonText => IsDesktopTreeVisible ? "收起桌面树" : "固定到桌面";
    public bool DesktopTreeTopmost => _state.Settings.DesktopTreeTopmost;
    public bool BlacklistEnabled => _state.Settings.BlacklistEnabled;
    public int IdleInterruptMinutes => _state.Settings.IdleInterruptMinutes;
    public string IdleRuleText => _state.Settings.IdleInterruptMinutes == 0
        ? "仅系统休眠会中断"
        : $"无操作 {_state.Settings.IdleInterruptMinutes} 分钟或系统休眠会中断";

    public string LastInterruption
    {
        get => _lastInterruption;
        private set
        {
            if (SetProperty(ref _lastInterruption, value))
            {
                OnPropertyChanged(nameof(HasInterruptionNotice));
            }
        }
    }

    public bool HasInterruptionNotice => !string.IsNullOrWhiteSpace(LastInterruption);

    public void ResumeActiveSession()
    {
        if (!IsActive)
        {
            return;
        }

        _engine.ResumeIfPossible();
        OnPropertyChanged(nameof(IsActive));
        OnPropertyChanged(nameof(IsIdle));
        OnPropertyChanged(nameof(DisplayTree));
        OnPropertyChanged(nameof(SessionTreeName));
    }

    public bool StartSession()
    {
        if (!CanStart)
        {
            return false;
        }

        LastInterruption = string.Empty;
        _engine.Start(SelectedTree.Id, GoalTitle, SelectedMinutes);
        OnPropertyChanged(nameof(IsActive));
        OnPropertyChanged(nameof(IsIdle));
        OnPropertyChanged(nameof(CanStart));
        OnPropertyChanged(nameof(DisplayTree));
        OnPropertyChanged(nameof(ActiveGoalTitle));
        OnPropertyChanged(nameof(TargetMinutes));
        OnPropertyChanged(nameof(TargetMinutesLabel));
        OnPropertyChanged(nameof(TreeScale));
        OnPropertyChanged(nameof(SessionTreeImage));
        return true;
    }

    public void AbandonSession()
    {
        _engine.Abandon();
    }

    public void SetSelectedTree(TreeSpecies tree)
    {
        if (IsActive)
        {
            return;
        }

        SelectedTree = tree;
        _state.Settings.SelectedTreeId = tree.Id;
        if (SelectedMinutes < tree.MinimumMinutes)
        {
            SelectedMinutes = tree.MinimumMinutes;
        }
        _store.TrySave(_state);
        OnPropertyChanged(nameof(DisplayTree));
        OnPropertyChanged(nameof(SessionTreeName));
        OnPropertyChanged(nameof(SessionTreeChinese));
        OnPropertyChanged(nameof(SessionTreeTier));
        OnPropertyChanged(nameof(SessionTreeAccent));
        OnPropertyChanged(nameof(SessionTreeImage));
        OnPropertyChanged(nameof(TreeScale));
        OnPropertyChanged(nameof(ActiveGoalTitle));
        ResetIdlePreview();
        OnPropertyChanged(nameof(SessionTreeImage));
    }

    public TreeSpecies? FindTree(string id) => _treeMap.GetValueOrDefault(id);

    public void ToggleDesktopTree()
    {
        SetDesktopTreeVisible(!_state.Settings.ShowDesktopTree);
    }

    public void SetDesktopTreeVisible(bool value)
    {
        _state.Settings.ShowDesktopTree = value;
        _store.TrySave(_state);
        OnPropertyChanged(nameof(IsDesktopTreeVisible));
        OnPropertyChanged(nameof(DesktopPinButtonText));
        DesktopTreeVisibilityChanged?.Invoke(this, EventArgs.Empty);
    }

    public void SetDesktopTreeTopmost(bool value)
    {
        _state.Settings.DesktopTreeTopmost = value;
        _store.TrySave(_state);
        OnPropertyChanged(nameof(DesktopTreeTopmost));
    }

    public void SaveDesktopTreePosition(double left, double top)
    {
        if (double.IsNaN(left) || double.IsNaN(top))
        {
            return;
        }

        _state.Settings.DesktopTreeLeft = left;
        _state.Settings.DesktopTreeTop = top;
        _store.TrySave(_state);
    }

    public void SetBlacklistEnabled(bool value)
    {
        _state.Settings.BlacklistEnabled = value;
        _store.TrySave(_state);
        OnPropertyChanged(nameof(BlacklistEnabled));
        OnPropertyChanged(nameof(BlacklistSummary));
    }

    public bool TryAddBlacklist(string value, out string error)
    {
        var normalized = ForegroundGuard.NormalizeProcessName(value);
        if (string.IsNullOrWhiteSpace(normalized))
        {
            error = "请输入应用名称，例如 steam.exe";
            return false;
        }

        var ownProcess = ForegroundGuard.NormalizeProcessName(System.Diagnostics.Process.GetCurrentProcess().ProcessName);
        if (string.Equals(normalized, ownProcess, StringComparison.OrdinalIgnoreCase))
        {
            error = "不用把京都专注轻机枪自己加进来。";
            return false;
        }

        if (Blacklist.Any(item => string.Equals(item, normalized, StringComparison.OrdinalIgnoreCase)))
        {
            error = "这个应用已经在黑名单里了。";
            return false;
        }

        Blacklist.Add(normalized);
        _state.Settings.Blacklist = Blacklist.ToList();
        _store.TrySave(_state);
        RefreshBlacklistProperties();
        error = string.Empty;
        return true;
    }

    public void RemoveBlacklist(string value)
    {
        var existing = Blacklist.FirstOrDefault(item => string.Equals(item, value, StringComparison.OrdinalIgnoreCase));
        if (existing is null)
        {
            return;
        }

        Blacklist.Remove(existing);
        _state.Settings.Blacklist = Blacklist.ToList();
        _store.TrySave(_state);
        RefreshBlacklistProperties();
    }

    public void SetIdleInterruptMinutes(int value)
    {
        _state.Settings.IdleInterruptMinutes = Math.Clamp(value, 0, 240);
        _store.TrySave(_state);
        OnPropertyChanged(nameof(IdleInterruptMinutes));
        OnPropertyChanged(nameof(IdleRuleText));
    }

    public void ClearInterruptionNotice() => LastInterruption = string.Empty;

    public TreeSpecies? GetActiveTree()
    {
        var session = _engine.ActiveSession;
        return session is null ? null : _treeMap.GetValueOrDefault(session.TreeId);
    }

    private void Engine_Tick(object? sender, FocusTickEventArgs e)
    {
        ElapsedSeconds = e.ElapsedSeconds;
        RemainingSeconds = e.RemainingSeconds;
        Progress = e.Progress;
        OnPropertyChanged(nameof(DisplayTree));
        OnPropertyChanged(nameof(TreeScale));
    }

    private void Engine_Ended(object? sender, SessionEndedEventArgs e)
    {
        if (e.Record.Outcome == SessionOutcome.Interrupted)
        {
            LastInterruption = e.Record.Reason;
        }
        else
        {
            LastInterruption = string.Empty;
        }

        ElapsedSeconds = e.Record.ElapsedSeconds;
        RemainingSeconds = 0;
        Progress = e.Record.Outcome == SessionOutcome.Completed ? 1 : Progress;
        RebuildHistory();
        OnPropertyChanged(nameof(IsActive));
        OnPropertyChanged(nameof(IsIdle));
        OnPropertyChanged(nameof(CanStart));
        OnPropertyChanged(nameof(DisplayTree));
        OnPropertyChanged(nameof(TargetMinutes));
        OnPropertyChanged(nameof(TargetMinutesLabel));
        OnPropertyChanged(nameof(CompletedCount));
        OnPropertyChanged(nameof(CompletedMinutes));
        OnPropertyChanged(nameof(TotalFocusMinutes));
        OnPropertyChanged(nameof(CollectedTreeCount));
        OnPropertyChanged(nameof(TodayMinutes));
        OnPropertyChanged(nameof(CollectionProgressText));
        OnPropertyChanged(nameof(HasHistory));
        SessionEnded?.Invoke(this, e);
    }

    private void RebuildHistory()
    {
        History.Clear();
        foreach (var record in _state.Records.OrderByDescending(record => record.EndedUtc))
        {
            History.Add(new ForestRecordView(record, _treeMap.GetValueOrDefault(record.TreeId)));
        }
    }

    private void RefreshBlacklistProperties()
    {
        OnPropertyChanged(nameof(BlacklistSummary));
        OnPropertyChanged(nameof(Blacklist));
    }

    private void ResetIdlePreview()
    {
        if (IsActive)
        {
            return;
        }

        Progress = 0;
        ElapsedSeconds = 0;
        RemainingSeconds = SelectedMinutes * 60;
        OnPropertyChanged(nameof(SessionTreeImage));
    }

    private static string FormatSeconds(int seconds)
    {
        var span = TimeSpan.FromSeconds(Math.Max(0, seconds));
        return span.TotalHours >= 1
            ? $"{(int)span.TotalHours:00}:{span.Minutes:00}:{span.Seconds:00}"
            : $"{span.Minutes:00}:{span.Seconds:00}";
    }
}
