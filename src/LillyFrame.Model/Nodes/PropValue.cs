using System.Globalization;

namespace LillyFrame.Model.Nodes;

/// <summary>The type of a node prop, as declared by <see cref="PropSpec"/>.</summary>
public enum PropType
{
    String,
    Number,
    Integer,
    Bool,
}

/// <summary>An immutable, structurally comparable prop value.</summary>
public abstract record PropValue
{
    public abstract PropType Type { get; }

    public static PropValue From(string value) => new StringProp(value);

    public static PropValue From(double value) => new NumberProp(value);

    public static PropValue From(bool value) => new BoolProp(value);
}

public sealed record StringProp(string Value) : PropValue
{
    public override PropType Type => PropType.String;

    public override string ToString() => Value;
}

public sealed record NumberProp(double Value) : PropValue
{
    public override PropType Type => Math.Floor(Value) == Value ? PropType.Integer : PropType.Number;

    public override string ToString() => Value.ToString(CultureInfo.InvariantCulture);
}

public sealed record BoolProp(bool Value) : PropValue
{
    public override PropType Type => PropType.Bool;

    public override string ToString() => Value ? "true" : "false";
}
