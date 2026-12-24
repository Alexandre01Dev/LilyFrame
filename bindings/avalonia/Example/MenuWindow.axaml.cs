using System.ComponentModel;
using Avalonia.Controls;
using LilyFrame.Embed;

namespace Example;

public sealed partial class MenuWindow : Window
{
    public MenuWindow()
    {
        InitializeComponent();
        DataContext = new Settings();
        // What is the window's and not the view model's is given to the page here.
        Menu.Ready += (_, page) => page.Define("quit", () => Close());
    }
}

public sealed class Settings : INotifyPropertyChanged
{
    private string _name = "Ada";
    private int _volume = 60;
    private string _said = "Nothing is saved yet.";

    public event PropertyChangedEventHandler? PropertyChanged;

    public string Name
    {
        get => _name;
        set => Set(ref _name, value, nameof(Name));
    }

    public int Volume
    {
        get => _volume;
        set => Set(ref _volume, value, nameof(Volume));
    }

    public string Said
    {
        get => _said;
        private set => Set(ref _said, value, nameof(Said));
    }

    public void Save() => Said = $"Saved: {Name}, the sound at {Volume}.";

    private void Set<T>(ref T field, T value, string name)
    {
        field = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
    }
}
