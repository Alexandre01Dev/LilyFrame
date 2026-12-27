using System;
using System.Linq;
using Godot;
using LilyFrame;
using LilyFrame.Embed;

/// <summary>A player who walks between two fires, in 2D, and over it what the player has: hud.fletx and hud.moss, a Froglet
/// page. A click on a potion drinks it; the key H heals.</summary>
public partial class World : Node2D
{
    private static readonly Vector2[] FIRES = [new(420, 440), new(850, 300)];

    private readonly Player _player = new();
    private Page _hud = null!;
    private double _time;
    private double _burned;

    public override void _Ready()
    {
        _hud = GetNode<LilyFrameView>("Hud").Page!;
        // What the page may ask of the game.
        _hud.Define("price", _player.PriceOf);
        _hud.Define("use", (string item) =>
        {
            _player.Use(item);
            Tell();
        });
        // What the page changes by itself, when it heals.
        _hud.OnChange<int>("health", health => _player.Health = health);
        Tell();
    }

    public override void _UnhandledKeyInput(InputEvent @event)
    {
        if (@event is InputEventKey { Pressed: true, Keycode: Key.H })
        {
            _hud.Call("heal", 45);
        }
    }

    public override void _Process(double delta)
    {
        _time += delta;
        if (_time - _burned > 0.4 && FIRES.Any(fire => fire.DistanceTo(Place) < 100))
        {
            _burned = _time;
            _player.Hurt(3);
            Tell();
        }
        QueueRedraw();
    }

    public override void _Draw()
    {
        foreach (Vector2 fire in FIRES)
        {
            float flame = 30 + 5 * (float)Math.Sin(_time * 9 + fire.X);
            DrawCircle(fire, 100, new Color(0xf5a52418));
            DrawCircle(fire, flame, new Color(0xf5a524ff));
            DrawCircle(fire, flame / 2, new Color(0xfff1c2ff));
        }
        DrawCircle(Place, 22, new Color(0x5b8defff));
    }

    private Vector2 Place => new(640 + 330 * (float)Math.Cos(_time / 2), 370 + 160 * (float)Math.Sin(_time / 2));

    private void Tell()
    {
        _hud.Set("health", _player.Health);
        _hud.Set("items", _player.Bag);
    }
}
