using System.Globalization;
using System.Text;
using Andruna.Manager.Core.Sysd;

namespace Andruna.Manager.Core.Location;

/// <summary>
/// A city of the offline list (Assets/places.tsv, from Natural Earth's
/// populated places, ui/tools/make-places.py): names in English and Hebrew,
/// its country and region, its center, and the radius of its urban area (the
/// accuracy a choice of the city has).
/// </summary>
public sealed record Place(
    string Name,
    string NameHe,
    string Country,
    string CountryHe,
    string Region,
    double Latitude,
    double Longitude,
    uint RadiusM,
    long Population)
{
    /// <summary>"City, Country" in Hebrew when <paramref name="hebrew"/> and the list has the Hebrew names.</summary>
    public string Label(bool hebrew)
    {
        var name = hebrew && NameHe.Length > 0 ? NameHe : Name;
        var country = hebrew && CountryHe.Length > 0 ? CountryHe : Country;
        return country.Length > 0 ? $"{name}, {country}" : name;
    }

    /// <summary>The place as a location chosen by hand, with the city's extent as its accuracy.</summary>
    public ManualLocation ToLocation(bool hebrew) =>
        ManualLocation.FromDegrees(Latitude, Longitude, RadiusM, Label(hebrew))
        ?? throw new InvalidOperationException("a place outside the Earth");
}

/// <summary>The offline city list and its search (ADR 0136): no network, no other service.</summary>
public sealed class PlaceIndex
{
    private readonly List<(Place Place, string Key, string KeyHe, string Country)> _places;

    private PlaceIndex(List<Place> places)
    {
        _places = places.Select(p => (p, Normalize(p.Name), Normalize(p.NameHe), Normalize(p.Country + " " + p.CountryHe))).ToList();
    }

    public int Count => _places.Count;

    /// <summary>Reads the list (tab separated, one place per line, lines starting with # are comments).</summary>
    public static PlaceIndex Parse(IEnumerable<string> lines)
    {
        var list = new List<Place>();
        foreach (var line in lines)
        {
            if (line.Length == 0 || line[0] == '#')
            {
                continue;
            }

            var f = line.Split('\t');
            if (f.Length != 9 ||
                !double.TryParse(f[5], NumberStyles.Float, CultureInfo.InvariantCulture, out var lat) ||
                !double.TryParse(f[6], NumberStyles.Float, CultureInfo.InvariantCulture, out var lon) ||
                !uint.TryParse(f[7], NumberStyles.None, CultureInfo.InvariantCulture, out var radius) ||
                !long.TryParse(f[8], NumberStyles.None, CultureInfo.InvariantCulture, out var pop))
            {
                continue;
            }

            list.Add(new Place(f[0], f[1], f[2], f[3], f[4], lat, lon, Math.Max(radius, 1), pop));
        }

        return new PlaceIndex(list);
    }

    public static PlaceIndex Load(string path) => Parse(File.ReadLines(path, Encoding.UTF8));

    /// <summary>
    /// Places whose English or Hebrew name matches <paramref name="query"/>:
    /// names that start with it first, then names with a word that starts
    /// with it, then names that contain it; larger cities first in each. A
    /// part after a comma narrows by country ("Paris, United States").
    /// </summary>
    public IReadOnlyList<Place> Search(string query, int max = 20)
    {
        var parts = query.Split(',', 2);
        var q = Normalize(parts[0]);
        var country = parts.Length > 1 ? Normalize(parts[1]) : string.Empty;
        if (q.Length == 0)
        {
            return [];
        }

        var found = new List<(int Rank, Place Place)>();
        foreach (var (p, key, keyHe, c) in _places)
        {
            if (country.Length > 0 && !c.Contains(country, StringComparison.Ordinal))
            {
                continue;
            }

            var rank = Math.Min(Rank(key, q), Rank(keyHe, q));
            if (rank < 3)
            {
                found.Add((rank, p));
            }
        }

        // The list is sorted by population, largest first; the sort is stable.
        return found.OrderBy(f => f.Rank).Take(max).Select(f => f.Place).ToList();
    }

    private static int Rank(string name, string q)
    {
        if (name.Length == 0)
        {
            return 3;
        }

        if (name.StartsWith(q, StringComparison.Ordinal))
        {
            return 0;
        }

        if (name.Contains(" " + q, StringComparison.Ordinal) || name.Contains("-" + q, StringComparison.Ordinal))
        {
            return 1;
        }

        return name.Contains(q, StringComparison.Ordinal) ? 2 : 3;
    }

    /// <summary>Lower case, no diacritics or Hebrew points, single spaces.</summary>
    public static string Normalize(string s)
    {
        var sb = new StringBuilder(s.Length);
        foreach (var c in s.Normalize(NormalizationForm.FormD))
        {
            var cat = CharUnicodeInfo.GetUnicodeCategory(c);
            if (cat == UnicodeCategory.NonSpacingMark)
            {
                continue;
            }

            sb.Append(char.ToLowerInvariant(c));
        }

        return string.Join(' ', sb.ToString().Split(' ', StringSplitOptions.RemoveEmptyEntries));
    }
}
