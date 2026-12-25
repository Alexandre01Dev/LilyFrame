using LilyFrame.Embed;
using UnityEngine;
using UnityEngine.Scripting;

namespace LilyFrame.Samples
{
    /// <summary>The rules of a fight in Froglet, rules.flet beside this script, called as others call Lua. In the
    /// editor they change while the game plays, when the file is saved.</summary>
    public sealed class Rules : MonoBehaviour
    {
        public string File;

        private Script _rules;

        private void OnEnable()
        {
            _rules = LilyFrameFiles.OpenScript(File);
            _rules.Define("random", (int max) => Random.Range(0, max));
        }

        private void OnDisable()
        {
            _rules?.Dispose();
            _rules = null;
        }

        private void Start()
        {
            for (int turn = 0; _rules != null && turn < 3; turn++)
            {
                Strike();
                _rules.Call("levelUp");
            }
        }

        private void Update()
        {
            // A script that does not open says why once, in OnEnable: without one, no frame may use it.
            if (_rules == null)
            {
                return;
            }
            _rules.Update(out _);
            while (_rules.Poll(out PageEvent said))
            {
                if (said.Kind == EventKind.Console)
                {
                    Debug.Log(said.Text, this);
                }
            }
        }

        [ContextMenu("Strike")]
        public void Strike()
        {
            var hit = _rules.Call<Hit>("strike", 10, 3);
            Debug.Log($"{hit.Damage} at level {_rules.Get<int>("level")}{(hit.Critical ? ", critical" : "")}", this);
        }

        /// <summary>What Unity calls when the component is added, in the editor.</summary>
        private void Reset() => File = LilyFrameFiles.Beside(this, "rules.flet");

        /// <summary>The script's `record Hit`.</summary>
        [Preserve]
        public sealed class Hit
        {
            [Preserve] public int Damage;
            [Preserve] public bool Critical;
        }
    }
}
