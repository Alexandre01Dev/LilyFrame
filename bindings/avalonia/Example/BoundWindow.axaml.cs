using System;
using System.Collections.Generic;
using System.ComponentModel;
using Avalonia.Controls;
using Avalonia.Interactivity;
using LilyFrame.Embed;

namespace Example;

public sealed partial class BoundWindow : Window
{
    private readonly Shop _shop;

    public BoundWindow() : this("http://127.0.0.1:8123/shop.html")
    {
    }

    public BoundWindow(string address)
    {
        InitializeComponent();
        DataContext = _shop = new Shop(address);
    }

    // What the site gives the program: its `discount(percent)` changes the prices shown there, Off those that are paid.
    private void OnDiscount(object? sender, RoutedEventArgs e)
    {
        Discount.IsEnabled = false;
        _shop.Off = 25;
        Site.Page?.Send("discount", _shop.Off);
    }
}

/// <summary>The program's own: what is bought costs what is said here, whatever the site shows.</summary>
public sealed class Shop(string address) : INotifyPropertyChanged
{
    private static readonly Dictionary<string, int> PRICES = new() { ["Potion"] = 12, ["Sword"] = 90 };

    private int _gold = 100;
    private string _bought = "Nothing is bought yet.";

    public event PropertyChangedEventHandler? PropertyChanged;

    public string Address => address;

    /// <summary>The site that is bound: whose address it is.</summary>
    public string Site { get; } = new Uri(address).GetLeftPart(UriPartial.Authority);

    /// <summary>In percent.</summary>
    public int Off { get; set; }

    public int Gold
    {
        get => _gold;
        private set => Set(ref _gold, value, nameof(Gold));
    }

    public string Bought
    {
        get => _bought;
        private set => Set(ref _bought, value, nameof(Bought));
    }

    // (The site may give any name: one without a price is an error, of which it hears no more.)
    public string Buy(string item)
    {
        int price = (int)Math.Round(PRICES[item] * (100 - Off) / 100.0, MidpointRounding.AwayFromZero);
        if (price > Gold)
        {
            return "Not enough gold";
        }
        Gold -= price;
        Bought = $"Bought: {item}, for {price}.";
        return $"Sold: {item}";
    }

    private void Set<T>(ref T field, T value, string name)
    {
        field = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
    }
}
