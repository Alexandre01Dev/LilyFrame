using System;
using System.Collections.Generic;
using UnityEngine.Scripting;

namespace LilyFrame.Samples
{
    /// <summary>The game's own: it knows nothing of pages.</summary>
    public sealed class Player
    {
        public int Health = 70;

        public readonly List<Item> Bag = new List<Item>
        {
            new Item("Sword", 1, Rank.Epic),
            new Item("Potion", 5, Rank.Common),
        };

        public int PriceOf(string item) => item == "Sword" ? 250 : 12;

        public void Hurt(int damage) => Health = Math.Max(0, Health - damage);

        public void Use(string name)
        {
            Item item = Bag.Find(one => one.Name == name);
            if (item != null && name == "Potion")
            {
                Health = Math.Min(100, Health + 15);
                item.Count--;
                Bag.RemoveAll(one => one.Count == 0);
            }
        }
    }

    public enum Rank { Common, Rare, Epic }

    /// <summary>The page's `record Item`: its fields are found by their names, which a build may not strip.</summary>
    [Preserve]
    public sealed class Item
    {
        [Preserve] public string Name;
        [Preserve] public int Count;
        [Preserve] public Rank Rank;

        public Item(string name, int count, Rank rank) => (Name, Count, Rank) = (name, count, rank);
    }
}
