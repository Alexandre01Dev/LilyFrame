using LilyFrame.Embed;
using UnityEngine;
using UnityEngine.UI;

namespace LilyFrame.Samples
{
    /// <summary>A page of the web, the File of the page beside this, under an address bar that it makes.</summary>
    [RequireComponent(typeof(LilyFrameRawImage))]
    public sealed class Site : MonoBehaviour
    {
        private const float BAR = 30;

        private LilyFramePage _page;

        private void Start()
        {
            _page = GetComponent<LilyFramePage>();
            GameObject made = DefaultControls.CreateInputField(new DefaultControls.Resources());
            var bar = made.GetComponent<InputField>();
            bar.text = _page.File;
            bar.onSubmit.AddListener(Go);
            // Where the page shown really is, whatever it says of itself.
            _page.AddressChanged.AddListener(address => bar.text = address);

            // On the page's upper edge, as wide.
            var place = (RectTransform)made.transform;
            place.SetParent(transform, false);
            place.anchorMin = new Vector2(0, 1);
            place.anchorMax = new Vector2(1, 1);
            place.pivot = new Vector2(0.5f, 0);
            place.anchoredPosition = Vector2.zero;
            place.sizeDelta = new Vector2(0, BAR);
        }

        private void Go(string address)
        {
            try
            {
                _page.Show(Page.IsAddress(address) ? address : "https://" + address);
            }
            catch (EmbedException e)
            {
                // (Where no page of the web is shown, it says what is missing.)
                Debug.LogError(e.Message, this);
            }
        }

        /// <summary>What Unity calls when the component is added, in the editor.</summary>
        private void Reset() => GetComponent<LilyFramePage>().File = "https://example.com";
    }
}
