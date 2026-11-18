namespace LillyFrame.Style.Values;

/// <summary>Units of <see cref="Length"/>. <see cref="Auto"/> is a unit so that "length or auto" is one type.</summary>
public enum LengthUnit
{
    Px,
    Percent,
    Em,
    Rem,
    Vw,
    Vh,
    Ch,
    Fr,
    Auto,
}

/// <summary>A CSS-compatible length. Plain numbers in .fstyl are not lengths except <c>0</c>.</summary>
public readonly record struct Length(double Value, LengthUnit Unit)
{
    public static Length Zero => new Length(0, LengthUnit.Px);

    public static Length Auto => new Length(0, LengthUnit.Auto);

    public static Length Px(double value) => new Length(value, LengthUnit.Px);

    public bool IsAuto => Unit == LengthUnit.Auto;

    public static bool TryParseUnit(string unit, out LengthUnit result)
    {
        switch (unit)
        {
            case "px": result = LengthUnit.Px; return true;
            case "%": result = LengthUnit.Percent; return true;
            case "em": result = LengthUnit.Em; return true;
            case "rem": result = LengthUnit.Rem; return true;
            case "vw": result = LengthUnit.Vw; return true;
            case "vh": result = LengthUnit.Vh; return true;
            case "ch": result = LengthUnit.Ch; return true;
            case "fr": result = LengthUnit.Fr; return true;
            default: result = LengthUnit.Px; return false;
        }
    }

    public static string UnitText(LengthUnit unit) => unit switch
    {
        LengthUnit.Px => "px",
        LengthUnit.Percent => "%",
        LengthUnit.Em => "em",
        LengthUnit.Rem => "rem",
        LengthUnit.Vw => "vw",
        LengthUnit.Vh => "vh",
        LengthUnit.Ch => "ch",
        LengthUnit.Fr => "fr",
        _ => "",
    };

    /// <summary>CSS text; zero lengths keep their unit except px ("0").</summary>
    public string ToCss()
    {
        if (IsAuto)
        {
            return "auto";
        }

        if (Value == 0 && Unit == LengthUnit.Px)
        {
            return "0";
        }

        return CssNumber.Format(Value) + UnitText(Unit);
    }

    public override string ToString() => ToCss();
}

/// <summary>A time in milliseconds.</summary>
public readonly record struct Duration(double Milliseconds)
{
    public static Duration Zero => new Duration(0);

    /// <summary>Canonical CSS: always milliseconds ("160ms").</summary>
    public string ToCss() => CssNumber.Format(Milliseconds) + "ms";

    public override string ToString() => ToCss();
}

/// <summary>An angle in degrees.</summary>
public readonly record struct Angle(double Degrees)
{
    public string ToCss() => CssNumber.Format(Degrees) + "deg";

    public override string ToString() => ToCss();
}
