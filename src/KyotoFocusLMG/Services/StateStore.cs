using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;
using KyotoFocusLMG.Models;

namespace KyotoFocusLMG.Services;

public sealed class StateStore
{
    private readonly object _sync = new();
    private readonly JsonSerializerOptions _jsonOptions = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true,
        Converters = { new JsonStringEnumConverter() }
    };

    public StateStore()
    {
        DataDirectory = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "KyotoFocusLMG");
        StatePath = Path.Combine(DataDirectory, "state.json");
        Directory.CreateDirectory(DataDirectory);
        MigrateLegacyState();
    }

    public string DataDirectory { get; }
    public string StatePath { get; }

    private void MigrateLegacyState()
    {
        if (File.Exists(StatePath))
        {
            return;
        }

        var legacyDirectory = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "TokyoFocusLMG");
        var legacyState = Path.Combine(legacyDirectory, "state.json");
        if (!File.Exists(legacyState))
        {
            return;
        }

        try
        {
            File.Copy(legacyState, StatePath, overwrite: false);
        }
        catch
        {
            // A failed migration falls back to a clean local state.
        }
    }

    public AppState Load()
    {
        lock (_sync)
        {
            if (!File.Exists(StatePath))
            {
                return new AppState();
            }

            try
            {
                var json = File.ReadAllText(StatePath);
                var state = JsonSerializer.Deserialize<AppState>(json, _jsonOptions) ?? new AppState();
                Normalize(state);
                return state;
            }
            catch
            {
                var backupPath = StatePath + ".broken-" + DateTime.Now.ToString("yyyyMMdd-HHmmss");
                try { File.Copy(StatePath, backupPath, overwrite: false); } catch { }
                return new AppState();
            }
        }
    }

    public void Save(AppState state)
    {
        lock (_sync)
        {
            Normalize(state);
            Directory.CreateDirectory(DataDirectory);
            var tempPath = StatePath + ".tmp";
            var json = JsonSerializer.Serialize(state, _jsonOptions);
            File.WriteAllText(tempPath, json);
            File.Move(tempPath, StatePath, overwrite: true);
        }
    }

    public bool TrySave(AppState state)
    {
        try
        {
            Save(state);
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static void Normalize(AppState state)
    {
        state.Settings ??= new AppSettings();
        state.Settings.Blacklist ??= new List<string>();
        state.Records ??= new List<FocusRecord>();
        state.Settings.SelectedMinutes = Math.Clamp(state.Settings.SelectedMinutes, 5, 480);
        state.Settings.IdleInterruptMinutes = Math.Clamp(state.Settings.IdleInterruptMinutes, 0, 240);
    }
}
