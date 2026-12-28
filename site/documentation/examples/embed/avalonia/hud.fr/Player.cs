using System;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;

namespace Example;

public enum Rank { Common, Rare, Epic }

public sealed record Item(string Name, int Count, Rank Rank);

/// <summary>Le jeu lui-même : il ne connaît ni la fenêtre ni la page.</summary>
public sealed class Player : INotifyPropertyChanged
{
    private int _health = 25;

    public event PropertyChangedEventHandler? PropertyChanged;

    public int Health
    {
        get => _health;
        set
        {
            _health = Math.Clamp(value, 0, 100);
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Health)));
        }
    }

    public ObservableCollection<Item> Bag { get; } = [new("Sword", 1, Rank.Epic), new("Potion", 5, Rank.Common)];

    public int PriceOf(string item) => item == "Sword" ? 250 : 12;

    public void Hurt() => Health -= 20;

    public void Use(string name)
    {
        if (name != "Potion" || Bag.FirstOrDefault(item => item.Name == name) is not { } potion)
        {
            return;
        }
        Health += 15;
        if (potion.Count > 1)
        {
            Bag[Bag.IndexOf(potion)] = potion with { Count = potion.Count - 1 };
        }
        else
        {
            Bag.Remove(potion);
        }
    }
}
