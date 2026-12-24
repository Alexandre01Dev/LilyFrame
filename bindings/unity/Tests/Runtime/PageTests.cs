using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using LilyFrame.Embed;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.TestTools;
using UnityEngine.UI;

namespace LilyFrame.Tests
{
    /// <summary>The pages of the samples, used in Play mode through the components, without a person. They are copied
    /// to Application.temporaryCachePath/LilyFrame.Tests first, where their pictures are saved too.</summary>
    public sealed class PageTests
    {
        private const float PATIENCE = 60;

        private const string BOUND = @"<!doctype html>
            <style>:root{--accent:#f00} body{margin:0} div{height:40px;background:var(--accent)}</style>
            <div></div><b data-value=""health""></b>
            <script>
            lilyframe.provide({
                heal(amount) { return lilyframe.values.health += amount; },
                async told(item) { try { return await lilyframe.app.price(item); } catch (e) { return e.message; } },
                show(yes, text) { lilyframe.values.alive = yes; lilyframe.values.text = text; },
            });
            </script>";

        private readonly List<PageEvent> _said = new List<PageEvent>();
        private GameObject _scene;
        private Canvas _canvas;
        private LilyFramePage _page;

        [SetUp]
        public void SetUp()
        {
            _said.Clear();
            _scene = new GameObject("Scene", typeof(EventSystem));
            var canvas = new GameObject("Canvas", typeof(Canvas));
            canvas.transform.SetParent(_scene.transform, false);
            _canvas = canvas.GetComponent<Canvas>();
            _canvas.renderMode = RenderMode.ScreenSpaceOverlay;
        }

        [TearDown]
        public void TearDown() => UnityEngine.Object.Destroy(_scene);

        [UnityTest]
        public IEnumerator AFrogletPageIsBound([Values(false, true)] bool threaded)
        {
            NeedsFrog();
            string file = Copied("Hud/hud.fletx");
            var healths = new List<float>();
            var used = new ConcurrentQueue<string>();
            var value = new LilyFrameValue { Name = "health" };
            value.Number.AddListener(healths.Add);
            Show(file, threaded, 300, 260, value);
            Page hud = _page.Page;
            hud.Define("price", (string item) => item.Length);
            hud.Define<string>("use", used.Enqueue);
            hud.Set("health", 25);
            hud.Set("items", new[]
            {
                new { name = "Sword", count = 1, rank = "epic" },
                new { name = "Potion", count = 5, rank = "common" },
            });
            yield return Until(() => Shows(20, 49, 0xf5a524), "a low health has its colour");
            Click(40, 118);
            yield return Until(() => used.Count > 0, "a click on the second item");
            Assert.AreEqual("Potion", used.Single());

            Assert.AreEqual(70, hud.Call<int>("heal", 45));
            yield return Until(() => healths.Count > 0, "the scene hears of the page's change");
            Assert.AreEqual(70f, healths.Single());
            hud.SetStyle("color.accent", "#2f9e44");
            yield return Until(() => Shows(20, 49, 0x2f9e44), "a token of the page's styles");
            Save("hud.png");
            var wrong = Assert.Throws<EmbedException>(() => hud.Set("helth", 1));
            Assert.IsTrue(wrong.Message.Contains("health?"), wrong.Message);

            // Edit and see.
            string styles = Path.ChangeExtension(file, ".moss");
            hud.SetStyle("color.accent", "");
            File.WriteAllText(styles, File.ReadAllText(styles).Replace("#e5484d", "#0000ff"));
            yield return Until(() => Shows(20, 49, 0x0000ff), "a saved style is seen");
            Assert.AreEqual(70, hud.Get<int>("health"));
            string text = File.ReadAllText(file);
            LogAssert.Expect(LogType.Error, new Regex(@"hud\.fletx:\d+:\d+: "));
            File.WriteAllText(file, text.Replace("{health()}", "{helth()}"));
            yield return Until(() => _said.Exists(e => e.Kind == EventKind.Diagnostic), "a mistake is told");
            Assert.AreEqual(71, hud.Call<int>("heal", 1));
        }

        [UnityTest]
        public IEnumerator AFrogletScriptIsCalled()
        {
            NeedsFrog();
            string file = Copied("Rules/rules.flet");
            using (Script rules = LilyFrameFiles.OpenScript(file))
            {
                rules.Define("random", (int max) => 0);
                rules.Set("level", 2);
                Assert.AreEqual(34L, rules.Call<Dictionary<string, object>>("strike", 10, 3)["damage"]);
                Assert.AreEqual(3, rules.Call<int>("levelUp"));
                File.WriteAllText(file, File.ReadAllText(file).Replace("damage * 2", "damage * 3"));
                yield return Until(() =>
                {
                    rules.Update(out _);
                    return rules.Call<Dictionary<string, object>>("strike", 10, 0)["damage"].Equals(90L);
                }, "a saved rule is the game's, at the same level");
            }
            LogAssert.Expect(LogType.Error, new Regex(@"rules\.flet:1:40: "));
            File.WriteAllText(file, "export fun half(of: Int): Int { return off / 2; }\n");
            var wrong = Assert.Throws<EmbedException>(() => LilyFrameFiles.OpenScript(file));
            Assert.IsTrue(wrong.Message.Contains("rules.flet:1:40"), wrong.Message);
        }

        [UnityTest]
        public IEnumerator AnHtmlPageIsBound([Values(false, true)] bool threaded)
        {
            var told = new List<object>();
            var alive = new LilyFrameValue { Name = "alive" };
            alive.Toggle.AddListener(yes => told.Add(yes));
            alive.Text.AddListener(told.Add);
            var text = new LilyFrameValue { Name = "text" };
            text.Text.AddListener(told.Add);
            Show("", threaded, 300, 200, alive, text);
            Page page = _page.Page;
            page.ShowSources(("bound.html", BOUND));
            page.Set("health", 10);
            Assert.AreEqual(15, page.Call<int>("heal", 5));
            Assert.AreEqual(15, page.Get<int>("health"));
            page.Call("show", true, "\"Zoë\"");
            yield return Until(() => told.Count == 3, "values are told by their type");
            Assert.IsTrue(told.SequenceEqual(new object[] { true, "true", "\"Zoë\"" }), string.Join(" ", told));

            page.Define("price", (string item) => item.Length);
            Assert.AreEqual(5, page.Call<int>("told", "Sword"));
            page.Define("price", (string item) => item == "" ? 0 : throw new InvalidOperationException($"no {item}"));
            Assert.IsTrue(page.Call<string>("told", "Bow").Contains("InvalidOperationException: no Bow"), "a failure");
            page.Define("price", async (string item) =>
            {
                await Task.Delay(20);
                return item.Length * 2;
            });
            Task<int> later = page.CallAsync<int>("told", "Sword");
            yield return Until(() => later.IsCompleted, "a function that answers later");
            Assert.AreEqual(10, later.Result);

            yield return Until(() => Shows(5, 5, 0xff0000), "the page's own colour");
            page.SetStyle("--accent", "#00f");
            yield return Until(() => Shows(5, 5, 0x0000ff), "a style given by the game");
        }

        [UnityTest]
        public IEnumerator TheMenuIsUsed()
        {
            var volumes = new List<float>();
            var value = new LilyFrameValue { Name = "volume" };
            value.Number.AddListener(volumes.Add);
            Show(Copied("Menu/menu.html"), false, 294, 226, value);
            Page menu = _page.Page;
            string saved = null;
            menu.Set("name", "Ada");
            menu.Set("volume", 60);
            menu.Define("save", () => saved = menu.Get<string>("name"));
            yield return Until(() => _page.Texture.width == 294, "a picture");
            Click(260, 73);
            menu.Text(" L.");
            Click(245, 162);
            yield return Until(() => saved != null, "the Save button calls the game");
            Assert.AreEqual("Ada L.", saved);
            Assert.AreEqual(0, menu.Call<int>("change", -60));
            yield return Until(() => volumes.Count > 0, "the scene hears of the volume");
            Assert.AreEqual(0f, volumes.Single());
            Assert.IsTrue(menu.Get<bool>("muted"), "what the page finds of itself");
            yield return null;
            Save("menu.png");
        }

        [UnityTest]
        public IEnumerator APlainPageIsUsed([Values(false, true)] bool threaded)
        {
            Show(Copied("Page/page/index.html"), threaded, 480, 400);
            _page.Page.Post("{\"host\": \"Unity's tests\"}");
            yield return Until(() => Message("\"ready\""), "the page is ready");

            Click(100, 130);
            yield return Until(() => Message("\"count\":1"), "a click counts");
            Click(200, 180);
            yield return Until(
                () => _said.Exists(e => e.Kind == EventKind.Caret && e.Value == 1), "the field is typed in");
            Assert.AreEqual(_page.gameObject, EventSystem.current.currentSelectedGameObject);
            _page.Page.Text("Zoë");
            yield return Until(() => Message("\"name\":\"Zoë\""), "a name comes back");

            // The texture's first row is the page's top.
            Texture2D texture = _page.Texture;
            yield return Until(() => Shows(57, 130, 0x2f6fde), "the button is blue");
            Save("page.png");
            _canvas.scaleFactor = 2;
            ((RectTransform)_page.transform).sizeDelta = new Vector2(500, 420);
            yield return Until(() => texture.width == 1000 && texture.height == 840, "the picture has its new size");
            Assert.AreSame(texture, _page.Texture);
            Assert.IsTrue(Shows(114, 260, 0x2f6fde), "the button is blue at scale 2");

            Page page = _page.Page;
            UnityEngine.Object.Destroy(_page.gameObject);
            yield return null;
            var gone = Assert.Throws<EmbedException>(() => page.PointerMove(1, 1));
            Assert.AreEqual(Status.InvalidView, gone.Status);
            page.Dispose();
        }

        [UnityTest]
        public IEnumerator APageThatDoesNotExistIsTold()
        {
            LogAssert.Expect(LogType.Error, new Regex("no such page"));
            Show(Path.GetFullPath("no such page.html"), false, 100, 100);
            yield return null;
            Assert.Throws<EmbedException>(() => _page.Show("neither this one.html"));
        }

        // ---- What the tests share. ----

        private void Show(string file, bool threaded, int width, int height, params LilyFrameValue[] values)
        {
            // Made inactive: the page opens once it has its settings.
            var shown = new GameObject("Page", typeof(RectTransform));
            shown.SetActive(false);
            shown.transform.SetParent(_canvas.transform, false);
            ((RectTransform)shown.transform).sizeDelta = new Vector2(width, height);
            shown.AddComponent<LilyFrameRawImage>();
            _page = shown.GetComponent<LilyFramePage>();
            _page.File = file;
            _page.Threaded = threaded;
            _page.Values.AddRange(values);
            _page.Said += _said.Add;
            shown.SetActive(true);
        }

        /// <summary>A sample's page, in a folder where it may be built and changed.</summary>
        private static string Copied(string page)
        {
            string from = Path.GetFullPath(Path.Combine("Packages/com.lilyframe.embed/Samples~", page));
            string to = Path.Combine(Application.temporaryCachePath, "LilyFrame.Tests", page);
            string folder = Path.GetDirectoryName(to);
            if (Directory.Exists(folder))
            {
                Directory.Delete(folder, true);
            }
            Directory.CreateDirectory(folder);
            foreach (string file in Directory.GetFiles(Path.GetDirectoryName(from)))
            {
                File.Copy(file, Path.Combine(folder, Path.GetFileName(file)));
            }
            return to;
        }

        private static void NeedsFrog()
        {
            string named = Environment.GetEnvironmentVariable("LILYFRAME_FROG");
            string[] folders = (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator);
            bool Holds(string folder, string file) => File.Exists(Path.Combine(folder, file));
            if (string.IsNullOrEmpty(named) && !folders.Any(at => Holds(at, "frog") || Holds(at, "frog.exe")))
            {
                Assert.Ignore("not checked: no frog here");
            }
        }

        /// <summary>A click at a place of the page, by the way the EventSystem's modules take.</summary>
        private void Click(float x, float y)
        {
            var on = (RectTransform)_page.transform;
            Vector3 at = on.TransformPoint(on.rect.xMin + x, on.rect.yMax - y, 0);
            var pointer = new PointerEventData(EventSystem.current)
            {
                position = at,
                button = PointerEventData.InputButton.Left,
            };
            ExecuteEvents.Execute(_page.gameObject, pointer, ExecuteEvents.pointerEnterHandler);
            ExecuteEvents.Execute(_page.gameObject, pointer, ExecuteEvents.pointerMoveHandler);
            ExecuteEvents.Execute(_page.gameObject, pointer, ExecuteEvents.pointerDownHandler);
            ExecuteEvents.Execute(_page.gameObject, pointer, ExecuteEvents.pointerUpHandler);
        }

        private bool Message(string part) => _said.Exists(e => e.Kind == EventKind.Message && e.Text.Contains(part));

        private bool Shows(int x, int y, int rgb)
        {
            Color32 at = _page.Texture.GetPixel(x, y);
            return (at.r << 16 | at.g << 8 | at.b) == rgb && at.a == 0xff;
        }

        /// <summary>The page as it is seen: a PNG's first row is its top, and an image of Unity's its bottom.</summary>
        private void Save(string name)
        {
            Texture2D from = _page.Texture;
            var picture = new Texture2D(from.width, from.height, TextureFormat.BGRA32, false, true);
            for (int y = 0; y < from.height; y++)
            {
                for (int x = 0; x < from.width; x++)
                {
                    picture.SetPixel(x, from.height - 1 - y, from.GetPixel(x, y));
                }
            }
            string file = Path.Combine(Application.temporaryCachePath, "LilyFrame.Tests", name);
            File.WriteAllBytes(file, picture.EncodeToPNG());
            UnityEngine.Object.Destroy(picture);
        }

        private static IEnumerator Until(Func<bool> so, string what)
        {
            for (float end = Time.realtimeSinceStartup + PATIENCE; !so();)
            {
                Assert.Less(Time.realtimeSinceStartup, end, what);
                yield return null;
            }
        }
    }
}
