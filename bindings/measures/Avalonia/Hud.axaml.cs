using System.ComponentModel;
using System.Runtime.CompilerServices;
using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Measures;

public enum Rank { Common, Rare, Epic }

public sealed record Item(string Name, int Count, Rank Rank, int Price)
{
    public bool IsRare => Rank == Rank.Rare;

    public bool IsEpic => Rank == Rank.Epic;
}

public sealed class Player : INotifyPropertyChanged
{
    private int _health = 100;
    private IReadOnlyList<Item> _items = [];

    public event PropertyChangedEventHandler? PropertyChanged;

    public int Health
    {
        get => _health;
        set
        {
            _health = Math.Clamp(value, 0, 100);
            Changed();
            Changed(nameof(IsLow));
        }
    }

    public bool IsLow => Health < 30;

    public IReadOnlyList<Item> Items
    {
        get => _items;
        set
        {
            _items = value;
            Changed();
        }
    }

    public int Heal(int amount) => Health += amount;

    private void Changed([CallerMemberName] string? name = null) =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
}

public partial class Hud : UserControl
{
    public Hud() => InitializeComponent();

    public event Action<string>? Used;

    private void Use(object? sender, RoutedEventArgs e) => Used?.Invoke(((Item)((Button)sender!).DataContext!).Name);
}
