using System.Windows;
using System.Windows.Threading;
using KyotoFocusLMG.Models;
using Microsoft.Win32;

namespace KyotoFocusLMG.Services;

public sealed class FocusTickEventArgs : EventArgs
{
    public required ActiveSession Session { get; init; }
    public required int ElapsedSeconds { get; init; }
    public required int RemainingSeconds { get; init; }
    public required double Progress { get; init; }
}

public sealed class SessionEndedEventArgs : EventArgs
{
    public required FocusRecord Record { get; init; }
    public required string TreeId { get; init; }
}

public sealed class FocusEngine : IDisposable
{
    private readonly StateStore _store;
    private readonly AppState _state;
    private readonly DispatcherTimer _timer;
    private DateTime _lastTickUtc = DateTime.UtcNow;
    private DateTime _lastSavedHeartbeatUtc = DateTime.MinValue;
    private bool _suspendPending;
    private bool _disposed;

    public FocusEngine(StateStore store, AppState state)
    {
        _store = store;
        _state = state;
        _timer = new DispatcherTimer(DispatcherPriority.Normal)
        {
            Interval = TimeSpan.FromSeconds(1)
        };
        _timer.Tick += Timer_Tick;
        SystemEvents.PowerModeChanged += SystemEvents_PowerModeChanged;
    }

    public event EventHandler<FocusTickEventArgs>? Tick;
    public event EventHandler<SessionEndedEventArgs>? Ended;

    public ActiveSession? ActiveSession => _state.ActiveSession;
    public bool IsRunning => _state.ActiveSession is not null;

    public void ResumeIfPossible()
    {
        if (_state.ActiveSession is null)
        {
            return;
        }

        var session = _state.ActiveSession;
        var sinceHeartbeat = DateTime.UtcNow - session.LastHeartbeatUtc;
        if (sinceHeartbeat > TimeSpan.FromSeconds(90))
        {
            EndSession(SessionOutcome.Interrupted, "程序关闭或电脑休眠超过 90 秒，本次专注被中断。");
            return;
        }

        _lastTickUtc = DateTime.UtcNow;
        _lastSavedHeartbeatUtc = DateTime.UtcNow;
        _timer.Start();
        RaiseTick();
    }

    public void Start(string treeId, string goalTitle, int targetMinutes)
    {
        if (_state.ActiveSession is not null)
        {
            throw new InvalidOperationException("A focus session is already running.");
        }

        var now = DateTime.UtcNow;
        _state.ActiveSession = new ActiveSession
        {
            Id = Guid.NewGuid(),
            TreeId = treeId,
            GoalTitle = string.IsNullOrWhiteSpace(goalTitle) ? "一段安静的时间" : goalTitle.Trim(),
            TargetMinutes = Math.Clamp(targetMinutes, 1, 480),
            StartedUtc = now,
            LastHeartbeatUtc = now
        };
        _state.Settings.SelectedTreeId = treeId;
        _state.Settings.SelectedMinutes = Math.Clamp(targetMinutes, 5, 480);
        _state.Settings.GoalTitle = goalTitle.Trim();
        _lastTickUtc = now;
        _lastSavedHeartbeatUtc = now;
        _suspendPending = false;
        _store.TrySave(_state);
        _timer.Start();
        RaiseTick();
    }

    public void Abandon()
    {
        if (_state.ActiveSession is null)
        {
            return;
        }

        EndSession(SessionOutcome.Abandoned, "主动结束了本次专注。");
    }

    public void InterruptForExit()
    {
        if (_state.ActiveSession is null)
        {
            return;
        }

        EndSession(SessionOutcome.Interrupted, "专注尚未完成时退出了程序。");
    }

    private void Timer_Tick(object? sender, EventArgs e)
    {
        if (_state.ActiveSession is null || _suspendPending)
        {
            return;
        }

        var now = DateTime.UtcNow;
        var secondsSinceTick = (now - _lastTickUtc).TotalSeconds;
        _lastTickUtc = now;

        if (secondsSinceTick > 20)
        {
            EndSession(SessionOutcome.Interrupted, "检测到电脑休眠或程序长时间暂停，本次专注被中断。");
            return;
        }

        var session = _state.ActiveSession;
        var elapsed = Math.Max(0, (int)(now - session.StartedUtc).TotalSeconds);
        var targetSeconds = Math.Max(1, session.TargetMinutes * 60);
        if (elapsed >= targetSeconds)
        {
            EndSession(SessionOutcome.Completed, string.Empty);
            return;
        }

        if (_state.Settings.BlacklistEnabled)
        {
            var foreground = ForegroundGuard.GetForegroundApp();
            if (foreground is not null && MatchesBlacklist(foreground.ProcessName))
            {
                EndSession(
                    SessionOutcome.Interrupted,
                    $"黑名单应用「{foreground.ProcessName}」进入了前台。");
                return;
            }
        }

        if (_state.Settings.IdleInterruptMinutes > 0)
        {
            var idle = SystemIdle.GetIdleTime();
            if (idle >= TimeSpan.FromMinutes(_state.Settings.IdleInterruptMinutes))
            {
                EndSession(
                    SessionOutcome.Interrupted,
                    $"电脑已连续 {_state.Settings.IdleInterruptMinutes} 分钟没有操作，本次专注被中断。");
                return;
            }
        }

        if ((now - _lastSavedHeartbeatUtc).TotalSeconds >= 15)
        {
            session.LastHeartbeatUtc = now;
            _lastSavedHeartbeatUtc = now;
            _store.TrySave(_state);
        }

        Tick?.Invoke(this, new FocusTickEventArgs
        {
            Session = session,
            ElapsedSeconds = elapsed,
            RemainingSeconds = Math.Max(0, targetSeconds - elapsed),
            Progress = Math.Clamp(elapsed / (double)targetSeconds, 0, 1)
        });
    }

    private bool MatchesBlacklist(string processName)
    {
        return _state.Settings.Blacklist.Any(item =>
            string.Equals(
                ForegroundGuard.NormalizeProcessName(item),
                processName,
                StringComparison.OrdinalIgnoreCase));
    }

    private void EndSession(SessionOutcome outcome, string reason)
    {
        var session = _state.ActiveSession;
        if (session is null)
        {
            return;
        }

        var now = DateTime.UtcNow;
        var elapsed = Math.Max(0, (int)(now - session.StartedUtc).TotalSeconds);
        if (outcome == SessionOutcome.Completed)
        {
            elapsed = Math.Max(elapsed, session.TargetMinutes * 60);
        }

        var record = new FocusRecord
        {
            Id = session.Id,
            TreeId = session.TreeId,
            GoalTitle = session.GoalTitle,
            TargetMinutes = session.TargetMinutes,
            ElapsedSeconds = elapsed,
            StartedUtc = session.StartedUtc,
            EndedUtc = now,
            Outcome = outcome,
            Reason = reason
        };

        _state.Records.Insert(0, record);
        _state.ActiveSession = null;
        _timer.Stop();
        _suspendPending = false;
        _store.TrySave(_state);

        Tick?.Invoke(this, new FocusTickEventArgs
        {
            Session = session,
            ElapsedSeconds = elapsed,
            RemainingSeconds = 0,
            Progress = outcome == SessionOutcome.Completed ? 1 : Math.Clamp(elapsed / (double)(session.TargetMinutes * 60), 0, 1)
        });
        Ended?.Invoke(this, new SessionEndedEventArgs { Record = record, TreeId = session.TreeId });
    }

    private void SystemEvents_PowerModeChanged(object sender, PowerModeChangedEventArgs e)
    {
        if (e.Mode == PowerModes.Suspend)
        {
            _suspendPending = true;
            if (_state.ActiveSession is not null)
            {
                _state.ActiveSession.LastHeartbeatUtc = DateTime.UtcNow;
                _store.TrySave(_state);
            }
            return;
        }

        if (e.Mode != PowerModes.Resume)
        {
            return;
        }

        var dispatcher = Application.Current?.Dispatcher;
        if (dispatcher is null)
        {
            return;
        }

        dispatcher.BeginInvoke(() =>
        {
            if (_state.ActiveSession is not null)
            {
                EndSession(SessionOutcome.Interrupted, "电脑在专注期间进入休眠，本次专注被中断。");
            }
            _suspendPending = false;
        });
    }

    private void RaiseTick()
    {
        var session = _state.ActiveSession;
        if (session is null)
        {
            return;
        }

        var elapsed = Math.Max(0, (int)(DateTime.UtcNow - session.StartedUtc).TotalSeconds);
        var targetSeconds = Math.Max(1, session.TargetMinutes * 60);
        Tick?.Invoke(this, new FocusTickEventArgs
        {
            Session = session,
            ElapsedSeconds = elapsed,
            RemainingSeconds = Math.Max(0, targetSeconds - elapsed),
            Progress = Math.Clamp(elapsed / (double)targetSeconds, 0, 1)
        });
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }

        _disposed = true;
        _timer.Stop();
        _timer.Tick -= Timer_Tick;
        SystemEvents.PowerModeChanged -= SystemEvents_PowerModeChanged;
    }
}
