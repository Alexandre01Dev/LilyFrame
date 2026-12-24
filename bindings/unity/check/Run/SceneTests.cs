using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using LilyFrame;
using LilyFrame.Embed;
using LilyFrame.Tests;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.EventSystems;
using Object = UnityEngine.Object;

/// <summary>A scene with one component in a Canvas over the screen, and what a person does to it.</summary>
internal abstract class SceneTests
{
    protected GameObject Scene { get; private set; }

    protected EventSystem Events { get; private set; }

    protected LilyFramePage Shown { get; private set; }

    protected Page Page => Shown.Page;

    /// <summary>What the page said.</summary>
    protected List<PageEvent> Said { get; } = new List<PageEvent>();

    [TearDown]
    public void TearDown() => Object.Destroy(Scene);

    /// <summary>Adds a component as the editor does, and shows it once it has its settings.</summary>
    protected T Show<T>(float width, float height, float scale, Action<T> set = null)
        where T : MonoBehaviour
    {
        Scene = new GameObject("Scene", typeof(EventSystem));
        Events = Scene.GetComponent<EventSystem>();
        var canvas = new GameObject("Canvas", typeof(Canvas));
        canvas.transform.SetParent(Scene.transform, false);
        canvas.GetComponent<Canvas>().scaleFactor = scale;
        var shown = new GameObject("Shown", typeof(RectTransform));
        shown.SetActive(false);
        shown.transform.SetParent(canvas.transform, false);
        ((RectTransform)shown.transform).sizeDelta = new Vector2(width, height);
        T component = shown.AddComponent<T>();
        component.Tell("Reset");
        Shown = shown.GetComponent<LilyFramePage>();
        if (Shown != null)
        {
            Shown.Said += Said.Add;
        }
        set?.Invoke(component);
        shown.SetActive(true);
        return component;
    }

    /// <summary>A page of 480 by 400.</summary>
    protected T Open<T>(string file, Action<LilyFramePage> set = null)
        where T : LilyFrameInput => Show<T>(480, 400, 1, _ =>
    {
        Shown.File = file;
        Shown.Width = 480;
        Shown.Height = 400;
        set?.Invoke(Shown);
    });

    protected static IEnumerator Until(Func<bool> so, string what) => PageTests.Until(so, what);

    protected static IEnumerator Frames(int count)
    {
        for (int i = 0; i < count; i++)
        {
            yield return null;
        }
    }

    protected bool Says(string part) => Said.Exists(e => e.Kind == EventKind.Message && e.Text.Contains(part));

    /// <summary>The colour that the graphics card was given for a pixel, from the page's top left corner.</summary>
    protected int Colour(int x, int y)
    {
        int at = (y * Shown.Texture.width + x) * 4;
        byte[] bgra = Shown.Texture.Shown;
        return bgra[at + 2] << 16 | bgra[at + 1] << 8 | bgra[at];
    }

    /// <summary>The mouse, at a place of the page.</summary>
    protected PointerEventData At(float x, float y, PointerEventData.InputButton button = default)
    {
        var on = (RectTransform)Shown.transform;
        return new PointerEventData(Events)
        {
            position = on.TransformPoint(on.rect.xMin + x, on.rect.yMax - y, 0),
            button = button,
        };
    }

    protected void Tell<T>(PointerEventData e, ExecuteEvents.EventFunction<T> how)
        where T : IEventSystemHandler => Assert.IsTrue(ExecuteEvents.Execute(Shown.gameObject, e, how), "the page takes it");

    protected void Click(PointerEventData e)
    {
        Tell(e, ExecuteEvents.pointerEnterHandler);
        Tell(e, ExecuteEvents.pointerDownHandler);
        Tell(e, ExecuteEvents.pointerUpHandler);
    }

    protected void Click(float x, float y) => Click(At(x, y));
}
