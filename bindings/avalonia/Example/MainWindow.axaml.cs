using Avalonia.Controls;
using Avalonia.Interactivity;
using LilyFrame.Embed;

namespace Example;

public sealed partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        DataContext = new Player();
    }

    // The page's own function, `export fun heal(amount: Int): Int`. The health it changes comes back by the binding.
    private void OnRest(object? sender, RoutedEventArgs e) => Hud.Page?.Call<int>("heal", 20);
}
