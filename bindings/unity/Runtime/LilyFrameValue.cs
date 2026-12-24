using System;
using LilyFrame.Embed;
using UnityEngine;
using UnityEngine.Events;

namespace LilyFrame
{
    /// <summary>What the scene does when the page changes one of its values, set in the inspector: a volume that a
    /// page's slider moves may be an AudioSource's. What the game itself sets is not told.</summary>
    [Serializable]
    public sealed class LilyFrameValue
    {
        [Tooltip("Its name in the page: \"volume\".")]
        public string Name = "";
        [Tooltip("When it is a number.")]
        public UnityEvent<float> Number = new UnityEvent<float>();
        [Tooltip("When it is true or false.")]
        public UnityEvent<bool> Toggle = new UnityEvent<bool>();
        [Tooltip("Whatever it is: a text as it is, anything else as its JSON.")]
        public UnityEvent<string> Text = new UnityEvent<string>();

        internal void Tell(string json)
        {
            switch (json[0])
            {
                case '"':
                    json = Json.Parse(json).AsText();
                    break;
                case 't':
                case 'f':
                    Toggle.Invoke(json == "true");
                    break;
                case '-':
                case >= '0' and <= '9':
                    Number.Invoke((float)Json.Parse(json).AsFloat());
                    break;
            }
            Text.Invoke(json);
        }
    }
}
