using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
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

        /// <summary>Red, and green once it is clicked; blue where it finds lilyframe.</summary>
        internal const string SHOP = @"<!doctype html><title>Shop</title><body style=""margin:0""><script>
            document.body.style.background = window.lilyframe ? '#00c' : '#c80000';
            document.onclick = () => document.body.style.background = '#00c800';
            </script>";

        /// <summary>A button that buys, a link, and what the game may call and say there.</summary>
        private const string TRADER = @"<!doctype html><title>Trader</title>
            <style>body{margin:0} button,a{display:block;width:100px;height:100px}</style>
            <button>Buy</button><a>Elsewhere</a>
            <script>
            const program = globalThis.lilyframe, got = [];
            document.querySelector('button').onclick = async () => program.postMessage(await program.app.buy('Sword', 2));
            document.querySelector('a').onclick = () => { for (let i = 0; i < 20; i++) program?.postMessage(i); };
            program?.provide({ twice: (n) => n * 2 });
            if (program) program.onmessage = (said) => { got.push(said); program.postMessage({ echo: said }); };
            </script>";

        private readonly List<PageEvent> _said = new List<PageEvent>();
        private readonly List<LilyFrameSite> _sites = new List<LilyFrameSite>();
        private GameObject _scene;
        private Canvas _canvas;
        private LilyFramePage _page;

        [SetUp]
        public void SetUp()
        {
            _said.Clear();
            _sites.Clear();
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
            Save(_page.Texture, "hud.png");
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
            File.WriteAllText(file, text.Replace("value={health()}", "value={helth()}"));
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
            Save(_page.Texture, "menu.png");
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
            Save(_page.Texture, "page.png");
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

        /// <summary>A page of the web, from a server of the test's own on this machine.</summary>
        [UnityTest]
        public IEnumerator APageOfTheWebIsShown([Values(false, true)] bool threaded)
        {
            string own = Copied("Page/page/index.html");
            var addresses = new List<string>();
            using (var site = new Site(SHOP))
            {
                // (An address is one whatever the case of its scheme.)
                string asked = "HTTP" + site.Address.Substring(4);
                Show("", threaded, 480, 400);
                if (!LilyFramePage.Machine.Web)
                {
                    Assert.Throws<EmbedException>(() => _page.Show(asked));
                }
                NeedsTheWeb();
                _page.AddressChanged.AddListener(addresses.Add);
                _page.Show(asked);
                yield return Until(() => _said.Exists(e => e.Kind == EventKind.Loaded), "a page of the web is there");
                Assert.AreEqual("Shop", _said.Find(e => e.Kind == EventKind.Loaded).Text);
                Assert.AreEqual(site.Address, addresses.Single());
                Assert.AreEqual(site.Address, _page.Address);
                yield return Until(() => Shows(150, 100, 0xc80000), "its colour, and it has no window.lilyframe");
                Click(150, 100);
                yield return Until(() => Shows(150, 100, 0x00c800), "it answers a click");
                _page.Page.Set("secret", 1);
                yield return Until(
                    () => _said.Exists(e => e.Kind == EventKind.Console && e.Text.Contains("nothing of the")),
                    "nothing of the game's reaches it");
                Save(_page.Texture, "site.png");
            }
            _page.Show(own);
            yield return Until(() => Shows(57, 130, 0x2f6fde), "a page of the game's own after it");
            yield return Until(() => _page.Address == "" && addresses.Count == 2, "which has no address");
            LogAssert.Expect(LogType.Error, new Regex(@"127\.0\.0\.1:1"));
            _page.Show("http://127.0.0.1:1/");
            yield return Until(
                () => _said.Exists(e => e.Kind == EventKind.LoadFailed), "a refused address is told");
        }

        /// <summary>A site bound to the game, and another, which are two ports: what one is given is not the other's.
        /// </summary>
        [UnityTest]
        public IEnumerator ASiteIsBound([Values(false, true)] bool threaded)
        {
            NeedsTheWeb();
            using (var one = new Site(TRADER))
            using (var other = new Site(TRADER))
            {
                int sold = 0;
                bool stolen = false;
                var golds = new List<float>();
                var gold = new LilyFrameValue { Name = "gold" };
                gold.Number.AddListener(golds.Add);
                _sites.Add(new LilyFrameSite
                {
                    Origin = one.Origin,
                    Functions = { "buy", "break" },
                    Values = { "gold" },
                });
                Show(one.Address, threaded, 480, 400, gold);
                Page page = _page.Page;
                page.Define("buy", (string item, int count) => $"Sold: {sold += count} {item}");
                page.Define("steal", () => stolen = true);
                page.Define("break", (string path) => path == "" ? 0 : throw new InvalidOperationException("why it fails"));
                page.Set("gold", 40);
                page.Set("secret", 1);
                yield return Until(() => Arrived(one), "a site that is bound");

                Click(50, 50);
                yield return Until(() => Message("Sold: 2 Sword"), "it calls a function of the game's");
                Assert.AreEqual(42, page.Call<int>("twice", 21));
                page.Post("[\"a\"]");
                yield return Until(() => Message("{\"echo\":[\"a\"]}"), "a message, there and back");
                Assert.AreEqual("[40,false]", page.RunJson("[program.values.gold, 'secret' in program.values]", one.Origin));
                page.RunJson("program.values.gold = 7; 0");
                yield return Until(() => golds.Count > 0, "the scene hears of a value it writes");
                Assert.AreEqual(7f, golds.Single());
                Assert.AreEqual(7, page.Get<int>("gold"));
                string Why(string call) => page.RunJson($"program.app.{call}.then(() => 'done', (e) => e.message)");
                Assert.IsTrue(Why("steal()") != "\"done\"" && !stolen, "a function that is not named is refused");
                LogAssert.Expect(LogType.Error, new Regex("why it fails"));
                string why = Why("break('a')");
                Assert.IsTrue(why.Contains("break failed") && !why.Contains("why"), $"a site is not told why one fails: {why}");

                // The user follows a link.
                void Link() => page.RunJson($"document.querySelector('a').href = '{other.Address}'; 0", one.Origin);
                Link();
                _said.Clear();
                Click(50, 150);
                yield return Until(() => Arrived(other), "a link leads elsewhere");
                Assert.IsTrue(_page.CanGoBack && !_page.CanGoForward, "with a way back");
                Assert.AreEqual("\"undefined\"", page.RunJson("typeof program", other.Origin));
                var gone = Assert.Throws<EmbedException>(() => page.RunJson("1", one.Origin));
                Assert.AreEqual(Status.Nothing, gone.Status);
                gone = Assert.Throws<EmbedException>(() => page.Call("twice", 21));
                Assert.AreEqual(Status.CallFailed, gone.Status);
                Assert.AreEqual(40, page.Get<int>("gold"));
                _page.GoBack();
                yield return Until(() => Arrived(one), "the first is there again");
                Assert.IsTrue(!_page.CanGoBack && _page.CanGoForward, "with a way forward");
                Assert.AreEqual(8, page.Call<int>("twice", 4));
                _page.GoForward();
                yield return Until(() => Arrived(other), "the second");
                Assert.IsTrue(!page.Go(Step.Forward), "nowhere to go");

                // What the game says is for the page whose address it was told, though another is there already:
                // after a long frame, the first one's last messages and the other's address are taken together.
                page.Allow(other.Origin);
                string known = _page.Address;
                _page.AddressChanged.AddListener(address => known = address);
                void Speak() => page.Post($"\"{known}\"");
                _page.Said += said =>
                {
                    if (said.Kind == EventKind.Message && !said.Text.Contains("echo"))
                    {
                        Speak();
                    }
                };
                foreach (int hitch in new[] { 0, threaded ? 2000 : 0 })
                {
                    _page.GoBack();
                    yield return Until(() => Arrived(one), "back to it");
                    Link();
                    Click(50, 150);
                    Thread.Sleep(hitch);
                    while (known == one.Address)
                    {
                        Speak();
                        yield return null;
                    }
                    Speak();
                    yield return Until(() => Arrived(other), "and away");
                    string got = page.RunJson("got.length > 0 ? got.filter((said) => said !== location.href) : 'none'", other.Origin);
                    Assert.AreEqual("[]", got);
                }

                _page.GoBack();
                yield return Until(() => Arrived(one), "back, to take all from it");
                page.Disallow(one.Origin);
                _said.Clear();
                page.RunJson("setTimeout(() => program.postMessage('late')); program.app.buy('Sword', 1).catch(() => 0)");
                for (int i = 0; i < 20; i++)
                {
                    yield return null;
                }
                Assert.IsTrue(sold == 2 && !Message(""), "what is taken back is over");

                _said.Clear();
                page.ShowSources(("own.html", "<title>Own</title>"));
                yield return Until(() => _said.Exists(e => e.Kind == EventKind.Loaded), "a page of the game's own");
                Assert.IsTrue(_page.Address == "" && !_page.CanGoBack, "which has no address");
                int told = _said.FindIndex(e => e.Kind == EventKind.Address);
                Assert.IsTrue(told >= 0 && told < _said.FindIndex(e => e.Kind == EventKind.Loaded), "told before it is there");
            }
        }

        /// <summary>What a Start does, when the site goes elsewhere by itself meanwhile.</summary>
        [UnityTest]
        public IEnumerator WhatIsSaidBeforeTheFirstFrameIsForTheSiteOpened()
        {
            NeedsTheWeb();
            using (var other = new Site(TRADER))
            using (var one = new Site($"{TRADER}<script>location.href = '{other.Address}'</script>"))
            {
                Show("", false, 480, 400);
                Page page = _page.Page;
                page.Allow(one.Origin);
                page.Allow(other.Origin);
                page.Show(one.Address);
                bool Left()
                {
                    try
                    {
                        page.RunJson("0", other.Origin);
                        return true;
                    }
                    catch (EmbedException)
                    {
                        return false;
                    }
                }
                for (float end = Time.realtimeSinceStartup + PATIENCE; Time.realtimeSinceStartup < end && !Left();)
                {
                    page.WaitIdle(100);
                }
                page.Post("\"for the first\"");
                yield return Until(() => Arrived(other), "the other site's address is told");
                Assert.AreEqual("[]", page.RunJson("got", other.Origin));
            }
        }

        [UnityTest]
        public IEnumerator AFunctionThatThePageCallsMayDestroyIt()
        {
            NeedsTheWeb();
            using (var site = new Site(TRADER))
            {
                Show("", false, 480, 400);
                Page page = _page.Page;
                GameObject shown = _page.gameObject;
                page.Define("buy", (string item, int count) => UnityEngine.Object.DestroyImmediate(shown));
                page.Allow(site.Origin, new[] { "buy" });
                page.Show(site.Address);
                yield return Until(() => Arrived(site), "a site");
                Click(50, 50);
                yield return Until(() => _page == null, "the page is destroyed");
                yield return null;
                yield return null;
                var gone = Assert.Throws<EmbedException>(() => page.PointerMove(1, 1));
                Assert.AreEqual(Status.InvalidView, gone.Status);
            }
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

        /// <summary>A server with one page.</summary>
        internal sealed class Site : IDisposable
        {
            private readonly TcpListener _listener = new TcpListener(IPAddress.Loopback, 0);
            private readonly string _page;

            public Site(string page)
            {
                _page = page;
                _listener.Start();
                Origin = $"http://{_listener.LocalEndpoint}";
                Task.Run(Serve);
            }

            public string Origin { get; }

            public string Address => Origin + "/shop?q=%C3%A9#top";

            public void Dispose() => _listener.Stop();

            private void Serve()
            {
                try
                {
                    while (true)
                    {
                        using (TcpClient client = _listener.AcceptTcpClient())
                        using (var asks = new StreamReader(client.GetStream()))
                        {
                            while (!string.IsNullOrEmpty(asks.ReadLine()))
                            {
                            }
                            byte[] answer = Encoding.UTF8.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n"
                                + $"Content-Length: {_page.Length}\r\nConnection: close\r\n\r\n{_page}");
                            client.GetStream().Write(answer, 0, answer.Length);
                        }
                    }
                }
                catch (SocketException)
                {
                    // The test has ended.
                }
            }
        }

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
            _page.Sites.AddRange(_sites);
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

        internal static void NeedsFrog()
        {
            // (As the library looks for it: $LILYFRAME_FROG set to nothing says that there is none.)
            string named = Environment.GetEnvironmentVariable("LILYFRAME_FROG");
            string[] folders = (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator);
            bool Holds(string folder, string file) => File.Exists(Path.Combine(folder, file));
            if (named == "" || (named == null && !folders.Any(at => Holds(at, "frog") || Holds(at, "frog.exe"))))
            {
                Assert.Ignore("not checked: no frog here");
            }
        }

        internal static void NeedsTheWeb()
        {
            if (!LilyFramePage.Machine.Web)
            {
                Assert.Ignore("not checked: no page of the web is shown here");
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

        /// <summary>The page of a site is there, and nothing was said since.</summary>
        private bool Arrived(Site site) => _page.Address == site.Address
            && _said.LastOrDefault(e => e.Kind == EventKind.Loaded || e.Kind == EventKind.Address).Kind == EventKind.Loaded;

        private bool Message(string part) => _said.Exists(e => e.Kind == EventKind.Message && e.Text.Contains(part));

        private bool Shows(int x, int y, int rgb)
        {
            Color32 at = _page.Texture.GetPixel(x, y);
            return (at.r << 16 | at.g << 8 | at.b) == rgb && at.a == 0xff;
        }

        /// <summary>The page as it is seen: a PNG's first row is its top, and an image of Unity's its bottom.</summary>
        internal static void Save(Texture2D from, string name)
        {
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

        internal static IEnumerator Until(Func<bool> so, string what)
        {
            for (float end = Time.realtimeSinceStartup + PATIENCE; !so();)
            {
                Assert.Less(Time.realtimeSinceStartup, end, what);
                yield return null;
            }
        }
    }
}
