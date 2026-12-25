using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using LilyFrame;
using LilyFrame.Embed;
using LilyFrame.Tests;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.TestTools;
using UnityEngine.UI;

/// <summary>The components: what they show, and how they fail and end.</summary>
internal sealed class ComponentTests : SceneTests
{
    [UnityTest]
    public IEnumerator ARawImageShowsThePage()
    {
        Open<LilyFrameRawImage>("page");
        Texture2D texture = Shown.Texture;
        Assert.IsTrue(texture.width == 1 && texture.GetPixel(0, 0).a == 0 && texture.Linear, "clear until the page is drawn");
        yield return Until(() => Says("ready") && texture.width == 480, "a picture");
        RawImage image = Shown.GetComponent<RawImage>();
        Assert.AreSame(texture, image.texture);
        Assert.IsTrue(image.enabled && image.uvRect.height == -1, "upside down, as its first row is the page's top");
        Assert.AreEqual("LilyFrame/Interface", image.material.Shader.name);
        Assert.AreEqual(0x2f6fde, Colour(57, 130));

        yield return Frames(20);
        int applied = texture.Applied;
        yield return Frames(20);
        Assert.AreEqual(applied, texture.Applied);

        Said.Clear();
        Shown.gameObject.SetActive(false);
        Assert.IsTrue(!image.enabled, "hidden");
        Shown.gameObject.SetActive(true);
        yield return null;
        Assert.IsTrue(image.enabled && !Said.Exists(e => e.Kind == EventKind.Loaded), "shown again, and not loaded again");
    }

    [UnityTest]
    public IEnumerator AMeshShowsThePageAndIsClicked()
    {
        LilyFrameMesh mesh = Open<LilyFrameMesh>("page");
        yield return Until(() => Says("ready") && Shown.Texture.width == 480, "a picture");
        yield return null;
        MeshRenderer renderer = Shown.GetComponent<MeshRenderer>();
        Assert.IsTrue(renderer.enabled && renderer.sharedMaterial.mainTexture == Shown.Texture, "shown");
        Assert.AreEqual("LilyFrame/Surface", renderer.sharedMaterial.Shader.name);

        // The page's 100, 130, by its texture coordinates.
        float x = (Screen.width - MeshCollider.WIDTH) / 2 + 100 / 480f * MeshCollider.WIDTH;
        float y = (Screen.height + MeshCollider.HEIGHT) / 2 - 130 / 400f * MeshCollider.HEIGHT;
        Camera eye = Scene.AddComponent<Camera>();
        Click(new PointerEventData(Events)
        {
            position = new Vector2(x, y),
            enterEventCamera = eye,
            pressEventCamera = eye,
        });
        yield return Until(() => Says("\"count\":1"), "the button is clicked");
        Assert.IsTrue(!mesh.TryPlace(new Ray(default, default), out _), "beside it, nothing");
    }

    [UnityTest]
    public IEnumerator APageMayBeDestroyedByWhatItSays([Values(false, true)] bool threaded)
    {
        Open<LilyFrameRawImage>("page", page => page.Threaded = threaded);
        yield return Until(() => Says("ready"), "a page");
        Page page = Page;
        Shown.Said += _ => UnityEngine.Object.DestroyImmediate(Scene);
        page.LoadHtml("<title>Again</title>");
        yield return Until(() => Shown == null, "destroyed");
        AssertGone(page);
    }

    [UnityTest]
    public IEnumerator ASizeThatIsRefusedIsOneError()
    {
        LogAssert.Expect(LogType.Exception, new Regex("pixels a side"));
        Open<LilyFrameRawImage>("page", page => page.Width = 1000000);
        yield return Frames(5);
        Click(100, 130);
        Assert.IsTrue(Page == null && !Shown.GetComponent<RawImage>().enabled, "and nothing is drawn");
    }

    [UnityTest]
    public IEnumerator AfterASizeThatIsRefusedThePageGoesOn()
    {
        Open<LilyFrameRawImage>("page");
        yield return Until(() => Says("ready"), "a page");
        LogAssert.Expect(LogType.Exception, new Regex("pixels a side"));
        var place = (RectTransform)Shown.transform;
        place.sizeDelta = new Vector2(100000, 10);
        yield return Frames(5);
        place.sizeDelta = new Vector2(300, 200);
        yield return Until(() => Shown.Texture.width == 300, "the next size");
    }

    [UnityTest]
    public IEnumerator WhatAListenerThrowsLosesNothing()
    {
        LogAssert.Expect(LogType.Exception, new Regex("the game's own"));
        Open<LilyFrameRawImage>("page", page => page.Said += said =>
        {
            if (said.Kind == EventKind.Loaded)
            {
                throw new InvalidOperationException("the game's own");
            }
        });
        yield return Until(() => Says("ready"), "what comes after");
    }

    [UnityTest]
    public IEnumerator ThePagesConsoleIsUnitys()
    {
        LogAssert.Expect(LogType.Warning, new Regex("a warning"));
        LogAssert.Expect(LogType.Log, new Regex("^LilyFrame: x{1000}$"));
        LogAssert.Expect(LogType.Error, new Regex("an error"));
        Open<LilyFrameRawImage>("");
        Page.LoadHtml("<script>console.warn('a warning'); console.log('x'.repeat(1001));"
            + "setTimeout(() => console.error('an error'), 100)</script>");
        yield return Until(() => Debug.Errors.Any(), "its lines, one of them cut");
    }

    [UnityTest]
    public IEnumerator AnOriginThatIsNoneIsTold()
    {
        LogAssert.Expect(LogType.Error, new Regex("https://example.com/shop is not bound"));
        Open<LilyFrameRawImage>("page", page => page.Sites.Add(new LilyFrameSite { Origin = "https://example.com/shop" }));
        yield return Until(() => Says("ready"), "the page is there all the same");
    }

#if UNITY_EDITOR
    [UnityTest]
    public IEnumerator APageOpensAgainAfterAReloadOfTheScripts([Values(false, true)] bool threaded)
    {
        Open<LilyFrameRawImage>("page", page => page.Threaded = threaded);
        yield return Until(() => Says("ready"), "a page");
        Page before = Page;
        UnityEditor.AssemblyReloadEvents.Reload();
        AssertGone(before);
        Shown.gameObject.SetActive(false);
        Shown.gameObject.SetActive(true);
        Said.Clear();
        yield return Until(() => Says("ready"), "another");
    }

    [UnityTest]
    public IEnumerator APlayerForMacOSIsGivenWhatShowsTheWeb()
    {
        PageTests.NeedsTheWeb();
        Type type = typeof(LilyFramePage).Assembly.GetType("LilyFrame.LilyFrameBuild");
        List<(string From, string To)> Given(UnityEditor.BuildTarget target)
        {
            var context = new UnityEditor.Build.BuildPlayerContext
            {
                BuildPlayerOptions = new UnityEditor.BuildPlayerOptions { target = target },
            };
            ((UnityEditor.Build.BuildPlayerProcessor)Activator.CreateInstance(type)).PrepareForBuild(context);
            return context.Added;
        }
        (string from, string to) = Given(UnityEditor.BuildTarget.StandaloneOSX).Single();
        Assert.IsTrue(File.Exists(Path.Combine(from, "froglight")), from);
        Assert.AreEqual("LilyFrame/web", to);
        Assert.AreEqual(0, Given(UnityEditor.BuildTarget.StandaloneWindows64).Count);
        yield break;
    }
#else
    [UnityTest]
    public IEnumerator APlayerFindsItsPages()
    {
        string file = Path.GetFullPath(Path.Combine(Application.streamingAssetsPath, "ui/hud.fletx"));
        Assert.AreEqual(file, LilyFrameFiles.PathOf("ui/hud.fletx"));
        Assert.AreEqual(file, LilyFrameFiles.PathOf("Assets/StreamingAssets/ui/hud.fletx"));
        yield break;
    }

    [UnityTest]
    public IEnumerator APlayerShowsAPageThatWasBuilt()
    {
        PageTests.NeedsFrog();
        Open<LilyFrameRawImage>("built/hud.fletx");
        Page.Set("health", 25);
        yield return Until(() => Shown.Texture.width == 480 && Colour(20, 49) == 0xf5a524, "it has no compiler");
    }

    [UnityTest]
    public IEnumerator APlayerRefusesAPageThatWasNotBuilt()
    {
        LogAssert.Expect(LogType.Error, new Regex("not built"));
        Open<LilyFrameRawImage>("source/hud.fletx");
        yield return Until(() => Said.Exists(e => e.Kind == EventKind.LoadFailed), "and says so");
    }
#endif

    private static void AssertGone(Page page) =>
        Assert.AreEqual(Status.InvalidView, Assert.Throws<EmbedException>(() => page.PointerMove(1, 1)).Status);
}
