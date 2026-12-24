using Godot;
using LilyFrame;
using LilyFrame.Embed;

/// <summary>A settings menu in HTML, CSS and JavaScript (menu.html), bound as a Froglet page is.</summary>
public partial class Menu : Control
{
    private const string SETTINGS = "user://settings.cfg";

    public override void _Ready()
    {
        Page menu = GetNode<LilyFrameView>("Page").Page!;
        var settings = new ConfigFile();
        settings.Load(SETTINGS);
        menu.Set("name", settings.GetValue("player", "name", "Ada").AsString());
        menu.Set("volume", Mathf.RoundToInt(Mathf.DbToLinear(AudioServer.GetBusVolumeDb(0)) * 100));
        menu.OnChange<int>("volume", volume => AudioServer.SetBusVolumeDb(0, Mathf.LinearToDb(volume / 100f)));
        menu.Define("save", () =>
        {
            settings.SetValue("player", "name", menu.Get<string>("name"));
            settings.Save(SETTINGS);
        });
        menu.Define("quit", () => GetTree().Quit());
    }
}
