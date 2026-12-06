using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using LilyFrame.Style.Moss;

namespace LilyFrame.Tests;

/// <summary>
/// The fixture a browser compares with hand-written CSS (tests/browser/moss-forms.mjs): <c>forms.moss</c> compiles
/// to the committed <c>forms.css</c>, and the page of <c>forms.dom.json</c> gets the committed class attributes
/// (<c>forms.classes.json</c>). The browser check reads those two files, so that it needs no compiler.
/// Regenerate them with <c>LILYFRAME_UPDATE_GOLDENS=1</c>, review the diff, and run the browser check again.
/// </summary>
public sealed class MossFormsFixtureTests
{
    private static string Fixture(string name) => Path.Combine(MossLayoutParityTests.FixtureSourceDirectory(),
        "moss-forms", name);

    [Fact]
    public void TheFormsFixtureCompilesToItsCommittedCssAndClasses()
    {
        MossModuleDescription module = MossModuleDescriber.Describe(File.ReadAllText(Fixture("forms.moss")),
            "forms.moss");
        Assert.True(module.IsSuccess, string.Join("\n", module.Diagnostics.Where(d => d.IsError)
            .Select(d => $"{d.Line}:{d.Column} {d.Code} {d.Message}")));
        JsonNode dom = JsonNode.Parse(File.ReadAllText(Fixture("forms.dom.json")))!;

        JsonObject bodies = new JsonObject();
        foreach (JsonNode? body in dom["bodies"]!.AsArray())
        {
            bodies[body!["name"]!.GetValue<string>()] = module.ClassAttributeFor("app", Variants(body));
        }

        JsonObject elements = new JsonObject();
        void Visit(JsonNode node)
        {
            foreach (JsonNode? child in node["children"]?.AsArray() ?? new JsonArray())
            {
                elements[child!["id"]!.GetValue<string>()] = module.ClassAttributeFor(
                    child["style"]!.GetValue<string>(), Variants(child));
                Visit(child);
            }
        }

        Visit(dom);
        string classes = new JsonObject { ["bodies"] = bodies, ["elements"] = elements }.ToJsonString(
            new JsonSerializerOptions
            {
                WriteIndented = true,
                Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
            }).Replace("\r\n", "\n", StringComparison.Ordinal) + "\n";

        // The sheet alone, without the page base: the hand-written sheet starts from the browser's defaults too.
        Compare("forms.css", module.Css + "\n");
        Compare("forms.classes.json", classes);
    }

    private static Dictionary<string, string> Variants(JsonNode node)
    {
        Dictionary<string, string> values = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (KeyValuePair<string, JsonNode?> pair in node["variants"]?.AsObject() ?? new JsonObject())
        {
            values.Add(pair.Key, pair.Value!.GetValue<string>());
        }

        return values;
    }

    private static void Compare(string name, string actual)
    {
        string path = Fixture(name);
        if (Environment.GetEnvironmentVariable("LILYFRAME_UPDATE_GOLDENS") == "1")
        {
            File.WriteAllText(path, actual, new UTF8Encoding(false));
        }

        Assert.True(File.Exists(path), $"{name} is missing; generate it with LILYFRAME_UPDATE_GOLDENS=1");
        string golden = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        Assert.True(golden == actual,
            $"{name} is stale; regenerate it with LILYFRAME_UPDATE_GOLDENS=1, review the diff, and re-run "
            + "tests/browser/moss-forms.mjs in Chromium.");
    }
}
