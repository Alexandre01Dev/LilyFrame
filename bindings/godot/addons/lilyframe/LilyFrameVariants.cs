#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using LilyFrame.Embed;
using Json = LilyFrame.Embed.Json;

namespace LilyFrame;

/// <summary>Godot's values as a page's, and back. (Godot's own Json reads every number as a float.)</summary>
internal static class LilyFrameVariants
{
    /// <summary>As deep as the library reads.</summary>
    private const int DEPTH = 128;

    public static string ToJson(Variant value)
    {
        var to = new JsonWriter();
        Write(to, value, DEPTH);
        return to.ToString();
    }

    public static Variant FromJson(string json) => Read(Json.Parse(json).To<object?>());

    private static void Write(JsonWriter to, Variant value, int depth)
    {
        if (depth < 0)
        {
            throw new ArgumentException($"a value nests past {DEPTH} levels: does it hold itself?");
        }
        switch (value.VariantType)
        {
            case Variant.Type.Nil:
                to.Null();
                break;
            case Variant.Type.Bool:
                to.Bool(value.AsBool());
                break;
            case Variant.Type.Int:
                to.Int(value.AsInt64());
                break;
            case Variant.Type.Float:
                to.Float(value.AsDouble());
                break;
            case Variant.Type.String:
            case Variant.Type.StringName:
            case Variant.Type.NodePath:
                to.Text(value.AsString());
                break;
            case Variant.Type.Dictionary:
                to.StartObject();
                foreach ((Variant name, Variant held) in value.AsGodotDictionary())
                {
                    to.Name(name.AsString());
                    Write(to, held, depth - 1);
                }
                to.EndObject();
                break;
            case Variant.Type.Array:
            case Variant.Type.PackedByteArray:
            case Variant.Type.PackedInt32Array:
            case Variant.Type.PackedInt64Array:
            case Variant.Type.PackedFloat32Array:
            case Variant.Type.PackedFloat64Array:
            case Variant.Type.PackedStringArray:
                to.StartList();
                foreach (Variant one in value.AsGodotArray())
                {
                    Write(to, one, depth - 1);
                }
                to.EndList();
                break;
            default:
                throw new ArgumentException($"a page has no {value.VariantType}: give it a number, a text, true or "
                    + "false, an Array or a Dictionary of them");
        }
    }

    private static Variant Read(object? value)
    {
        switch (value)
        {
            case bool yes:
                return yes;
            case long whole:
                return whole;
            case double number:
                return number;
            case string text:
                return text;
            case List<object?> list:
                return new Godot.Collections.Array(list.Select(Read));
            case Dictionary<string, object?> members:
                var all = new Godot.Collections.Dictionary();
                foreach ((string name, object? held) in members)
                {
                    all[name] = Read(held);
                }
                return all;
            default:
                return default;
        }
    }
}
