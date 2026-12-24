using System.Collections;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using LilyFrame;
using LilyFrame.Embed;
using LilyFrame.Samples;
using LilyFrame.Tests;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.TestTools;
using UnityEngine.UI;

/// <summary>The samples, added to an object as their users add them.</summary>
internal sealed class SampleTests : SceneTests
{
    [UnityTest]
    public IEnumerator TheSite()
    {
        if (!LilyFramePage.Machine.Web)
        {
            LogAssert.Expect(LogType.Error, new Regex("the page cannot be shown"));
            Show<Site>(480, 400, 2, _ => Shown.File = "https://127.0.0.1:1/");
            yield return null;
            LogAssert.Expect(LogType.Error, new Regex("."));
            In<InputField>().onSubmit.Invoke("127.0.0.1:1");
            yield break;
        }
        using (var site = new PageTests.Site(PageTests.SHOP))
        {
            Show<Site>(480, 400, 2, _ => Shown.File = site.Address);
            yield return Until(() => Shown.Texture.width == 960 && Colour(300, 200) == 0xc80000, "the site");
            var bar = In<InputField>();
            yield return Until(() => bar.text == site.Address, "its address");
            LogAssert.Expect(LogType.Error, new Regex(@"127\.0\.0\.1:1"));
            bar.onSubmit.Invoke("http://127.0.0.1:1/");
            yield return Until(() => Debug.Errors.Any(), "an address that does not answer");
            Assert.AreEqual(site.Address, Shown.Address);
            Page.LoadHtml("<title>Own</title>");
            yield return Until(() => bar.text == "", "a page of the game's own has none");
        }
    }

    [UnityTest]
    public IEnumerator TheShop()
    {
        PageTests.NeedsTheWeb();
        using (var site = new PageTests.Site(File.ReadAllText("Packages/com.lilyframe.embed/Samples~/Bound/shop.html")))
        {
            Show<Bound>(360, 260, 2, bound => bound.Address = site.Address);
            IEnumerator Shows(string id, string text) => Until(
                () => Shown.Address == site.Address && Page.RunJson($"{id}.textContent") == $"\"{text}\"", text);
            void Buy(string item)
            {
                int[] at = Json.Parse(Page.RunJson($"(({{ x, y }}) => [Math.round(x) + 9, Math.round(y) + 9])"
                    + $"(document.querySelector('[data-item={item}]').getBoundingClientRect())")).To<int[]>();
                Click(at[0], at[1]);
            }
            yield return Shows("gold", "100");
            var bought = In<Text>();
            var discount = In<Button>();
            Buy("Potion");
            yield return Until(() => bought.text == "Bought: Potion, for 12. 88 gold left.", "a potion is bought");
            yield return Shows("said", "Sold: Potion");
            yield return Shows("gold", "88");
            discount.onClick.Invoke();
            yield return Shows("said", "25% off!");
            Assert.IsTrue(!discount.interactable, "one discount");
            Buy("Sword");
            yield return Until(() => bought.text == "Bought: Sword, for 68. 20 gold left.", "at the game's price");
            Buy("Sword");
            yield return Shows("said", "Not enough gold");
            yield return Frames(20);
            PageTests.Save(Shown.Texture, "sample-bound.png");
        }
    }

    [UnityTest]
    public IEnumerator ThePage()
    {
        Open<LilyFrameRawImage>("page", page => page.gameObject.AddComponent<LilyFrameExample>());
        yield return Until(() => Logs("The page says {\"kind\":\"ready\"}"), "what the page says");
    }

#if UNITY_EDITOR
    [UnityTest]
    public IEnumerator TheMenu()
    {
        Show<Menu>(294, 226, 2);
        yield return Until(() => Shown.Texture.width == 588, "the menu");
        yield return Frames(20);
        Assert.AreEqual(100, Page.Get<int>("volume"));
        Assert.AreEqual("Ada", Page.Get<string>("name"));
        Page.Call("change", -60);
        yield return Until(() => AudioListener.volume == 0.4f, "the volume is the game's");
        Click(245, 162);
        yield return Until(() => PlayerPrefs.GetString("name", "") == "Ada", "Save");
        Click(180, 162);
        yield return Until(() => Application.Left, "Quit");
        PageTests.Save(Shown.Texture, "sample-menu.png");
    }

    [UnityTest]
    public IEnumerator TheHud()
    {
        PageTests.NeedsFrog();
        Hud hud = Show<Hud>(292, 152, 2);
        yield return Until(() => Shown.Texture.width == 584, "the hud");
        yield return Frames(20);
        Click(40, 118);
        yield return Until(() => Page.GetJson("items").Contains("\"Potion\",\"count\":4"), "a click drinks a potion");
        int health = Page.Get<int>("health");
        yield return Until(() => Page.Get<int>("health") == health - 3, "the world hurts");
        hud.Heal();
        yield return Until(() => Page.Get<int>("health") > health, "the page heals");
        Assert.IsTrue(Logs("Healed: "), "and says how much");
        yield return Frames(20);
        PageTests.Save(Shown.Texture, "sample-hud.png");
    }

    [UnityTest]
    public IEnumerator TheRules()
    {
        PageTests.NeedsFrog();
        Show<Rules>(1, 1, 1);
        yield return Until(() => Logs("14 at level 1, critical") && Logs("54 at level 3, critical"), "three turns");
    }
#endif

    /// <summary>What a sample made in its scene.</summary>
    private T In<T>() => Scene.transform.GetComponentInChildren<T>();

    private static bool Logs(string part) => Debug.Lines.Any(line => line.Type == LogType.Log && line.Text.Contains(part));
}
