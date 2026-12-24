using LilyFrame.Embed;
using UnityEngine;

namespace LilyFrame.Samples
{
    /// <summary>A health bar and a bag over the game: hud.fletx and hud.moss, the Froglet page beside this script. It
    /// shows what the player has, and a click on an item uses it.</summary>
    [RequireComponent(typeof(LilyFrameRawImage))]
    public sealed class Hud : MonoBehaviour
    {
        private readonly Player _player = new Player();
        private Page _hud;

        private void Start()
        {
            _hud = GetComponent<LilyFramePage>().Page;
            // What the page may ask of the game.
            _hud.Define<string, int>("price", _player.PriceOf);
            _hud.Define<string>("use", Use);
            // What the page changes by itself, when it heals.
            _hud.OnChange<int>("health", health => _player.Health = health);
            Show();
            InvokeRepeating(nameof(Burn), 1, 1);
        }

        /// <summary>A function of the page's; also in this component's menu, in the inspector.</summary>
        [ContextMenu("Heal")]
        public void Heal() => Debug.Log($"Healed: {_hud.Call<int>("heal", 45)}");

        private void Use(string item)
        {
            _player.Use(item);
            Show();
        }

        /// <summary>The world is not kind.</summary>
        private void Burn()
        {
            _player.Hurt(3);
            Show();
        }

        private void Show()
        {
            _hud.Set("health", _player.Health);
            _hud.Set("items", _player.Bag);
        }

        /// <summary>What Unity calls when the component is added, in the editor.</summary>
        private void Reset()
        {
            var page = GetComponent<LilyFramePage>();
            page.File = LilyFrameFiles.Beside(this, "hud.fletx");
            page.Transparent = true;
        }
    }
}
