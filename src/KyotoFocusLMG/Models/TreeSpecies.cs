using System.Text.Json.Serialization;
using System.Windows.Media;

namespace KyotoFocusLMG.Models;

public enum TreeTier
{
    Common = 0,
    Fine = 1,
    Famous = 2,
    Sacred = 3
}

public sealed class TreeSpecies
{
    public string Id { get; set; } = string.Empty;
    public string NameJp { get; set; } = string.Empty;
    public string Kana { get; set; } = string.Empty;
    public string NameZh { get; set; } = string.Empty;
    public string Scientific { get; set; } = string.Empty;
    public int Tier { get; set; }
    public string Season { get; set; } = string.Empty;
    public string Habitat { get; set; } = string.Empty;
    public string Accent { get; set; } = "#5D7057";
    public string Description { get; set; } = string.Empty;
    public string Visual { get; set; } = string.Empty;

    [JsonIgnore]
    public TreeTier TierKind => (TreeTier)Math.Clamp(Tier, 0, 3);

    [JsonIgnore]
    public string TierLabel => TreeTierInfo.Label(TierKind);

    [JsonIgnore]
    public string TierJapanese => TreeTierInfo.JapaneseLabel(TierKind);

    [JsonIgnore]
    public int MinimumMinutes => TreeTierInfo.MinimumMinutes(TierKind);

    [JsonIgnore]
    public string MinimumLabel => $"目标至少 {MinimumMinutes} 分钟";

    [JsonIgnore]
    public string ImageUri => $"pack://application:,,,/Assets/Generated/Trees/{Id}.png";

    [JsonIgnore]
    public string GrowthGroup
    {
        get
        {
            var visual = Visual.ToLowerInvariant();
            if (visual.Contains("cedar") || visual.Contains("cypress") || visual.Contains("pine")
                || visual.Contains("fir") || visual.Contains("hemlock") || visual.Contains("yew"))
            {
                return "conifer";
            }
            if (visual.Contains("evergreen") || visual.Contains("glossy dark green"))
            {
                return "evergreen";
            }
            if (visual.Contains("crimson") || visual.Contains("scarlet") || visual.Contains("red-orange"))
            {
                return "red";
            }
            if (visual.Contains("golden autumn") || visual.Contains("golden yellow fan")
                || visual.Contains("golden fan-shaped") || visual.Contains("golden yellow leaves")
                || visual.Contains("yellow brown autumn"))
            {
                return "gold";
            }
            if (visual.Contains("blossom") || visual.Contains("flowers") || visual.Contains("flower spikes")
                || visual.Contains("pink bloom"))
            {
                return "blossom";
            }
            return "green";
        }
    }

    [JsonIgnore]
    public string SaplingImageUri => $"pack://application:,,,/Assets/Generated/Growth/sapling_{GrowthGroup}.png";

    [JsonIgnore]
    public string MediumImageUri => $"pack://application:,,,/Assets/Generated/Growth/medium_{GrowthGroup}.png";

    [JsonIgnore]
    public Brush AccentBrush
    {
        get
        {
            try
            {
                return (Brush)new BrushConverter().ConvertFromString(Accent)!;
            }
            catch
            {
                return Brushes.DarkOliveGreen;
            }
        }
    }
}

public static class TreeTierInfo
{
    public static string Label(TreeTier tier) => tier switch
    {
        TreeTier.Common => "常木",
        TreeTier.Fine => "良木",
        TreeTier.Famous => "名木",
        TreeTier.Sacred => "神木",
        _ => "常木"
    };

    public static string JapaneseLabel(TreeTier tier) => tier switch
    {
        TreeTier.Common => "常の木",
        TreeTier.Fine => "良き木",
        TreeTier.Famous => "名木",
        TreeTier.Sacred => "神木",
        _ => "常の木"
    };

    public static int MinimumMinutes(TreeTier tier) => tier switch
    {
        TreeTier.Common => 15,
        TreeTier.Fine => 30,
        TreeTier.Famous => 60,
        TreeTier.Sacred => 120,
        _ => 15
    };
}
