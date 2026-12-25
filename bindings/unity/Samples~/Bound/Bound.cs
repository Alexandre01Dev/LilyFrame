using System;
using System.Collections.Generic;
using LilyFrame.Embed;
using UnityEngine;
using UnityEngine.UI;

namespace LilyFrame.Samples
{
    /// <summary>A site bound to the game: shop.html, beside this script, once `python3 -m http.server 8123 --bind 127.0.0.1`
    /// serves its folder. The prices and the purse are the game's, which sells, and gives a discount with a button of its own.
    /// </summary>
    [RequireComponent(typeof(LilyFrameRawImage))]
    public sealed class Bound : MonoBehaviour
    {
        private const float ROW = 30;

        public string Address = "http://127.0.0.1:8123/shop.html";

        private readonly Dictionary<string, int> _prices = new Dictionary<string, int> { ["Potion"] = 12, ["Sword"] = 90 };
        private int _gold = 100;
        private int _off;
        private Page _shop;
        private Text _bought;
        private Button _discount;

        private void Start()
        {
            _shop = GetComponent<LilyFramePage>().Page;
            _shop.Define<string, string>("buy", Buy);
            string site = new Uri(Address).GetLeftPart(UriPartial.Authority);
            _shop.Allow(site, functions: new[] { "buy" }, values: new[] { "gold" });
            _shop.Show(Address);
            _shop.Set("gold", _gold);

            _bought = Under(DefaultControls.CreateText(new DefaultControls.Resources()), 0, 0.7f).GetComponent<Text>();
            _bought.text = "Nothing is bought yet.";
            _discount = Under(DefaultControls.CreateButton(new DefaultControls.Resources()), 0.7f, 1).GetComponent<Button>();
            _discount.GetComponentInChildren<Text>().text = "25% off";
            _discount.onClick.AddListener(Discount);
        }

        /// <summary>The site names an item, and may send anything: what it costs is looked up here.</summary>
        private string Buy(string item)
        {
            if (!_prices.TryGetValue(item, out int price))
            {
                return "Not for sale";
            }
            price = Mathf.RoundToInt(price * (100 - _off) / 100f);
            if (price > _gold)
            {
                return "Not enough gold";
            }
            _gold -= price;
            _shop.Set("gold", _gold);
            _bought.text = $"Bought: {item}, for {price}. {_gold} gold left.";
            return $"Sold: {item}";
        }

        /// <summary>A function of the site's.</summary>
        private void Discount()
        {
            _off = 25;
            _shop.Send("discount", _off);
            _discount.interactable = false;
        }

        /// <summary>Puts a control on the page's lower edge, over a part of its width.</summary>
        private GameObject Under(GameObject control, float from, float to)
        {
            var place = (RectTransform)control.transform;
            place.SetParent(transform, false);
            place.anchorMin = new Vector2(from, 0);
            place.anchorMax = new Vector2(to, 0);
            place.pivot = new Vector2(0.5f, 1);
            place.anchoredPosition = Vector2.zero;
            place.sizeDelta = new Vector2(0, ROW);
            return control;
        }
    }
}
