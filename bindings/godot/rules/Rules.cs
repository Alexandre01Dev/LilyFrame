using Godot;
using LilyFrame;
using LilyFrame.Embed;

/// <summary>The rules of a fight in Froglet (rules.flet), called as others call Lua. In a game run by the editor they
/// change while it plays, when the file is saved.</summary>
public partial class Rules : Node
{
    private LilyFrame.Embed.Script _rules = null!;

    public override void _Ready()
    {
        // A script that does not open says why once, here: without one, no frame may use it.
        SetProcess(false);
        _rules = LilyFrameFiles.OpenScript("res://rules/rules.flet");
        SetProcess(true);
        _rules.Define("random", (int max) => (int)(GD.Randi() % max));
        for (int turn = 0; turn < 3; turn++)
        {
            Hit hit = _rules.Call<Hit>("strike", 10, 3);
            GD.Print($"level {_rules.Get<int>("level")}: {hit.Damage}{(hit.Critical ? ", critical" : "")}");
            _rules.Call("levelUp");
        }
    }

    public override void _Process(double delta)
    {
        _rules.Update(out _);
        while (_rules.Poll(out PageEvent said))
        {
            if (said.Kind == EventKind.Console)
            {
                GD.Print($"the script says {said.Text}");
            }
        }
    }

    public override void _ExitTree() => _rules?.Dispose();
}

/// <summary>The script's `record Hit`.</summary>
public record Hit(int Damage, bool Critical);
