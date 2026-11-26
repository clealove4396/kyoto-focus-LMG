using System.Text.Json.Serialization;

namespace TokyoFocusLMG.Models;

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum SessionOutcome
{
    Completed,
    Interrupted,
    Abandoned
}

public sealed class AppState
{
    public int Version { get; set; } = 1;
    public AppSettings Settings { get; set; } = new();
    public ActiveSession? ActiveSession { get; set; }
    public List<FocusRecord> Records { get; set; } = new();
}

public sealed class AppSettings
{
    public string SelectedTreeId { get; set; } = "somei_yoshino";
    public int SelectedMinutes { get; set; } = 25;
    public string GoalTitle { get; set; } = string.Empty;
    public bool ShowDesktopTree { get; set; }
    public bool DesktopTreeTopmost { get; set; } = true;
    public double DesktopTreeLeft { get; set; } = double.NaN;
    public double DesktopTreeTop { get; set; } = double.NaN;
    public int IdleInterruptMinutes { get; set; } = 15;
    public bool BlacklistEnabled { get; set; } = true;
    public List<string> Blacklist { get; set; } = new();
}

public sealed class ActiveSession
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public string TreeId { get; set; } = string.Empty;
    public string GoalTitle { get; set; } = string.Empty;
    public int TargetMinutes { get; set; }
    public DateTime StartedUtc { get; set; } = DateTime.UtcNow;
    public DateTime LastHeartbeatUtc { get; set; } = DateTime.UtcNow;
}

public sealed class FocusRecord
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public string TreeId { get; set; } = string.Empty;
    public string GoalTitle { get; set; } = string.Empty;
    public int TargetMinutes { get; set; }
    public int ElapsedSeconds { get; set; }
    public DateTime StartedUtc { get; set; }
    public DateTime EndedUtc { get; set; }
    public SessionOutcome Outcome { get; set; }
    public string Reason { get; set; } = string.Empty;

    [JsonIgnore]
    public bool IsCompleted => Outcome == SessionOutcome.Completed;

    [JsonIgnore]
    public int ElapsedMinutes => Math.Max(0, (int)Math.Round(ElapsedSeconds / 60d));
}
