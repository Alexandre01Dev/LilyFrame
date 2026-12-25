using LilyFrame.Embed;
using UnityEngine;

namespace LilyFrame.Samples
{
    /// <summary>A settings menu in HTML, CSS and JavaScript, menu.html beside this script, bound as a Froglet page is.
    /// </summary>
    [RequireComponent(typeof(LilyFrameRawImage))]
    public sealed class Menu : MonoBehaviour
    {
        private void Start()
        {
            Page menu = GetComponent<LilyFramePage>().Page;
            menu.Set("name", PlayerPrefs.GetString("name", "Ada"));
            menu.Set("volume", Mathf.RoundToInt(AudioListener.volume * 100));
            menu.OnChange<int>("volume", volume => AudioListener.volume = volume / 100f);
            menu.Define("save", () => PlayerPrefs.SetString("name", menu.Get<string>("name")));
            menu.Define("quit", Application.Quit);
        }

        /// <summary>What Unity calls when the component is added, in the editor.</summary>
        private void Reset() => GetComponent<LilyFramePage>().File = LilyFrameFiles.Beside(this, "menu.html");
    }
}
