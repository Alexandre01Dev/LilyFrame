using Godot;
using LilyFrame;

/// <summary>A page that is not the game's own (page/index.html): greets it, and prints what it says.</summary>
public partial class Main : Control
{
    public override void _Ready()
    {
        var page = GetNode<LilyFrameView>("Page");
        page.Message += json => GD.Print($"The page says {json}");
        page.OpenRequested += address => GD.Print($"The page asks for {address}");
        page.Post("{\"host\": \"Godot\"}");
    }
}
