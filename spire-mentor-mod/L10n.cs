// L10n.cs -- the mod's own UI language (English, Simplified Chinese, Japanese).
//
// The mod speaks the game's language: LocManager.Instance.Language is "zhs"
// in a game set to Simplified Chinese and "jpn" in one set to Japanese
// (SimLanguage.cs wires that probe in at startup), and every other language
// reads English, as before. Game content
// (card, relic, monster names) already comes from the game in its own
// language; this file covers only the strings the mod writes itself.
//
// Strings are keyed by their English text, gettext-style:
//   L10n.T("End turn")                 -> "End turn" / "结束回合"
//   L10n.F("Turn {0} · you: {1}", n, s) -> string.Format over the translation
// A string missing from the Chinese table falls back to its English key, so an
// untranslated label reads English, never blank. Formatting is always
// InvariantCulture (numbers keep their "." and no grouping), as the copy was.
//
// The tables are ZhText.*.cs, one per area of the mod, each a
// `static readonly (string En, string Zh)[]` field of the partial class
// ZhText; they are found by reflection, so a new table needs no
// registration. The Japanese tables are JaText.*.cs, the same shape
// (`(string En, string Ja)[]` fields of the partial class JaText). A key
// missing from a table falls back to English. tests/unit checks every literal
// T()/F() key has an entry in both with the same {n} placeholders.
//
// Game-free on purpose (tests/unit links it).

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Reflection;

namespace SpireMentor;

internal static class L10n
{
    /// <summary>The game's language code (LocManager.Language: "eng",
    /// "zhs", "deu"...), or null before the game has one. Set by
    /// SimLanguage at startup; tests set it directly.</summary>
    public static Func<string?>? GameLanguage;

    /// <summary>A forced language ("en" / "zh" / "ja") that wins over the game's,
    /// from the config's <c>language</c> key; null = follow the game.</summary>
    public static string? Override;

    /// <summary>"zh" when the mod should speak Simplified Chinese, "ja" for
    /// Japanese, else "en".</summary>
    public static string Lang
    {
        get
        {
            if (Override is "en" or "zh" or "ja")
            {
                return Override;
            }
            string? code;
            try
            {
                code = GameLanguage?.Invoke();
            }
            catch (Exception)
            {
                code = null;
            }
            return FromGameCode(code);
        }
    }

    public static bool IsZh => Lang == "zh";

    /// <summary>The mod speaks Japanese.</summary>
    public static bool IsJa => Lang == "ja";

    /// <summary>The mod's language for a game language code ("zhs" -> zh;
    /// "zht" too, should a build ship it: the Simplified table beats
    /// English for a Traditional reader; "jpn" -> ja). Everything else is
    /// English.</summary>
    public static string FromGameCode(string? code)
    {
        string c = (code ?? "").Trim().ToLowerInvariant();
        if (c is "zhs" or "zht" or "zh" || c.StartsWith("zh-", StringComparison.Ordinal) ||
            c.StartsWith("zh_", StringComparison.Ordinal))
        {
            return "zh";
        }
        if (c is "jpn" or "ja" or "jp" || c.StartsWith("ja-", StringComparison.Ordinal) ||
            c.StartsWith("ja_", StringComparison.Ordinal))
        {
            return "ja";
        }
        return "en";
    }

    /// <summary>A config value ("auto", "en", "zh", "zhs", "chinese", "ja",
    /// "jpn", "japanese", ...)
    /// as an <see cref="Override"/>: null for auto / unknown.</summary>
    public static string? ParseOverride(string? value)
    {
        string v = (value ?? "").Trim().ToLowerInvariant();
        return v switch
        {
            "en" or "eng" or "english" => "en",
            "zh" or "zhs" or "zh-hans" or "zh-cn" or "chinese" or "中文" => "zh",
            "ja" or "jpn" or "jp" or "ja-jp" or "japanese" or "日本語" => "ja",
            _ => null,
        };
    }

    /// <summary>BCP 47 tag for the mod's language ("en" / "zh" / "ja"), e.g. for the
    /// workbench URL's <c>?lang=</c>.</summary>
    public static string Tag => Lang;

    /// <summary><paramref name="en"/> in the mod's language.</summary>
    public static string T(string en)
    {
        Dictionary<string, string>? table = Lang switch
        {
            "zh" => Zh,
            "ja" => Ja,
            _ => null,
        };
        if (table == null)
        {
            return en;
        }
        return table.TryGetValue(en, out string? text) ? text : en;
    }

    /// <summary><see cref="T"/> then <c>string.Format</c> (InvariantCulture)
    /// with <paramref name="args"/> for {0}, {1}, ...</summary>
    public static string F(string en, params object?[] args)
    {
        string template = T(en);
        try
        {
            return string.Format(CultureInfo.InvariantCulture, template, args);
        }
        catch (FormatException)
        {
            // A broken translation never costs the line: fall back to English.
            return string.Format(CultureInfo.InvariantCulture, en, args);
        }
    }

    private static Dictionary<string, string>? _zh;

    /// <summary>Every ZhText table merged (English -> Chinese).</summary>
    internal static Dictionary<string, string> Zh => _zh ??= LoadZh();

    private static Dictionary<string, string>? _ja;

    /// <summary>Every JaText table merged (English -> Japanese).</summary>
    internal static Dictionary<string, string> Ja => _ja ??= Load(typeof(JaText));

    private static Dictionary<string, string> LoadZh() => Load(typeof(ZhText));

    private static Dictionary<string, string> Load(Type tables)
    {
        var map = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (FieldInfo f in tables.GetFields(
                     BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public))
        {
            if (f.GetValue(null) is (string, string)[] rows)
            {
                foreach ((string en, string text) in rows)
                {
                    map[en] = text;
                }
            }
        }
        return map;
    }
}

/// <summary>The Chinese tables (ZhText.*.cs). Each file adds one
/// <c>static readonly (string En, string Zh)[]</c> field.</summary>
internal static partial class ZhText
{
}

/// <summary>The Japanese tables (JaText.*.cs). Each file adds one
/// <c>static readonly (string En, string Ja)[]</c> field.</summary>
internal static partial class JaText
{
}
