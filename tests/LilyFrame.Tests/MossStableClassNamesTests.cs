using System.Text.RegularExpressions;
using LilyFrame.Style.Moss;

namespace LilyFrame.Tests;

/// <summary>
/// <see cref="MossClassNames.Stable"/>: a development build names a class by where its declaration is written, so an
/// edited value changes the style sheet only and a running page takes it without reloading its logic (FrogLight's
/// --watch restyles it). The cascade must stay the atomic one.
/// </summary>
public sealed class MossStableClassNamesTests
{
    private const string Sheet = """
        style button {
            padding: 4px 8px
            background: #1f3b2b
            color: #ffffff
        }
        style card { padding: 4px 8px; radius: 6px }
        """;

    private static MossModuleDescription Describe(string text, MossClassNames names) =>
        MossModuleDescriber.Describe(text, "app.moss", CssTokenExports.Default, names);

    [Fact]
    public void AnEditedValueKeepsEveryClassNameAndChangesTheCss()
    {
        MossModuleDescription before = Describe(Sheet, MossClassNames.Stable);
        MossModuleDescription after = Describe(Sheet.Replace("#1f3b2b", "#b0302a"), MossClassNames.Stable);
        Assert.True(before.IsSuccess && after.IsSuccess);

        Assert.Equal(before.ClassAttributeFor("button", null), after.ClassAttributeFor("button", null));
        Assert.Equal(before.ClassAttributeFor("card", null), after.ClassAttributeFor("card", null));
        Assert.Contains("#b0302a", after.Css, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("#1f3b2b", after.Css, StringComparison.OrdinalIgnoreCase);
    }

    [Fact]
    public void AtomicNamesFollowTheValueAsBefore()
    {
        MossModuleDescription before = Describe(Sheet, MossClassNames.Atomic);
        MossModuleDescription after = Describe(Sheet.Replace("#1f3b2b", "#b0302a"), MossClassNames.Atomic);

        Assert.NotEqual(before.ClassAttributeFor("button", null), after.ClassAttributeFor("button", null));
        Assert.Equal(MossModuleDescriber.Describe(Sheet, "app.moss").Css, before.Css);
        // Two styles with the same declaration share its class.
        Assert.Contains(before.ClassAttributeFor("card", null).Split(' '),
            name => before.ClassAttributeFor("button", null).Split(' ').Contains(name));
    }

    [Fact]
    public void NoClassIsSharedBetweenStylesOrSheets()
    {
        MossModuleDescription stable = Describe(Sheet, MossClassNames.Stable);
        string[] button = stable.ClassAttributeFor("button", null).Split(' ');
        string[] card = stable.ClassAttributeFor("card", null).Split(' ');
        Assert.Empty(button.Intersect(card));

        MossModuleDescription other = MossModuleDescriber.Describe(Sheet, "other.moss", CssTokenExports.Default,
            MossClassNames.Stable);
        Assert.Empty(button.Intersect(other.ClassAttributeFor("button", null).Split(' ')));
    }

    [Fact]
    public void TheCascadeIsTheAtomicOne()
    {
        // The atomic emitter orders a shared atom by its later registry property (MossCssCorrectnessTests): with stable
        // names, `b` must still clip.
        const string text = "style a { overflow: hidden }\nstyle b { overflow: visible; ellipsis: true }";
        MossModuleDescription stable = Describe(text, MossClassNames.Stable);
        string css = stable.Css;
        string[] b = stable.ClassAttributeFor("b", null).Split(' ');
        int visible = b.Select(name => css.IndexOf("." + name + "{overflow:visible;}", StringComparison.Ordinal)).Max();
        int hidden = b.Select(name => css.IndexOf("." + name + "{overflow:hidden;}", StringComparison.Ordinal)).Max();
        Assert.True(visible >= 0 && hidden > visible, css);

        // Every rule of the atomic sheet is in the stable one, under other names.
        static string[] Declarations(string sheet) => Regex.Matches(sheet, @"\.lf-[0-9a-f]{12}(\{[^}]*\})")
            .Select(match => match.Groups[1].Value).Distinct().Order(StringComparer.Ordinal).ToArray();
        Assert.Equal(Declarations(Describe(text, MossClassNames.Atomic).Css), Declarations(css));
    }

    [Fact]
    public void VariantsAndConditionsKeepTheirNamesToo()
    {
        const string text = """
            style pill {
                padding: 2px
                :hover { background: #eeeeee }
                variant tone: calm | loud {
                    calm { color: #224422 }
                    loud { color: #aa0000 }
                }
            }
            """;
        MossModuleDescription before = Describe(text, MossClassNames.Stable);
        MossModuleDescription after = Describe(text.Replace("#eeeeee", "#dddddd").Replace("#aa0000", "#ff0000"),
            MossClassNames.Stable);
        Assert.True(before.IsSuccess, string.Join("\n", before.Diagnostics.Select(d => d.Message)));
        foreach (string tone in new[] { "calm", "loud" })
        {
            Dictionary<string, string> variants = new() { ["tone"] = tone };
            Assert.Equal(before.ClassAttributeFor("pill", variants), after.ClassAttributeFor("pill", variants));
        }

        Assert.NotEqual(before.Css, after.Css);
    }
}
