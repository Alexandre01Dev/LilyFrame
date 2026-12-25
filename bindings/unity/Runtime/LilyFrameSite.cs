using System;
using System.Collections.Generic;
using UnityEngine;

namespace LilyFrame
{
    /// <summary>A site of the web that is bound to the game, set in the inspector: what its pages have of it. The same from
    /// a script: LilyFramePage.Page.Allow.</summary>
    [Serializable]
    public sealed class LilyFrameSite
    {
        [Tooltip("\"https://docs.example.com\", or \"https://*.example.com\" for all that is under it. Nothing after.")]
        public string Origin = "";
        [Tooltip("The functions it may call, by the names Page.Define gives them. Any script the site loads speaks for it: "
            + "check what they are given.")]
        public List<string> Functions = new List<string>();
        [Tooltip("The values it is given, and may write, by the names Page.Set gives them.")]
        public List<string> Values = new List<string>();
    }
}
