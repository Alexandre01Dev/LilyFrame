using System;
using System.Collections.Generic;

/// <summary>The game's own: it knows nothing of pages.</summary>
public sealed class Player
{
    public int Health { get; set; } = 70;

    public List<Item> Bag { get; } = [new("Sword", 1, Rank.Epic), new("Potion", 5, Rank.Common)];

    public int PriceOf(string item) => item == "Sword" ? 250 : 12;

    public void Hurt(int damage) => Health = Math.Max(0, Health - damage);

    public void Use(string name)
    {
        int at = Bag.FindIndex(item => item.Name == name);
        if (at >= 0 && name == "Potion")
        {
            Health = Math.Min(100, Health + 15);
            Bag[at] = Bag[at] with { Count = Bag[at].Count - 1 };
            Bag.RemoveAll(item => item.Count == 0);
        }
    }
}

public enum Rank { Common, Rare, Epic }

public record Item(string Name, int Count, Rank Rank);
