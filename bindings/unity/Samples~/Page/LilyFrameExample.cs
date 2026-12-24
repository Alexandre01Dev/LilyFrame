using LilyFrame;
using LilyFrame.Embed;
using UnityEngine;

/// <summary>A page that is not the game's own, beside a LilyFramePage: greets it, and prints what it says.</summary>
[RequireComponent(typeof(LilyFramePage))]
public sealed class LilyFrameExample : MonoBehaviour
{
    private LilyFramePage _page;

    private void OnEnable()
    {
        _page = GetComponent<LilyFramePage>();
        _page.Said += Hear;
        _page.Page?.Post("{\"host\": \"Unity\"}");
    }

    private void OnDisable() => _page.Said -= Hear;

    private void Hear(PageEvent said)
    {
        switch (said.Kind)
        {
            case EventKind.Message:
                Debug.Log($"The page says {said.Text}", this);
                break;
            case EventKind.Open:
                // A link to the web: whether to follow it is the application's to say.
                Debug.Log($"The page asks for {said.Text}", this);
                break;
        }
    }
}
