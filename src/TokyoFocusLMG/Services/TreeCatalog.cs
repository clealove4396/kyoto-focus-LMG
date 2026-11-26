using System.IO;
using System.Text.Json;
using System.Windows;
using TokyoFocusLMG.Models;

namespace TokyoFocusLMG.Services;

public static class TreeCatalog
{
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNameCaseInsensitive = true
    };

    public static IReadOnlyList<TreeSpecies> Load()
    {
        var uri = new Uri("pack://application:,,,/Assets/Data/trees.json", UriKind.Absolute);
        var resource = Application.GetResourceStream(uri)
            ?? throw new InvalidOperationException("Tree catalog resource is missing.");

        using var reader = new StreamReader(resource.Stream);
        var json = reader.ReadToEnd();
        return JsonSerializer.Deserialize<List<TreeSpecies>>(json, JsonOptions)
            ?? throw new InvalidOperationException("Tree catalog could not be read.");
    }
}
