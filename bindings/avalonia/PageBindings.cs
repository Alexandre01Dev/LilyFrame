// What a page shares with a view model, written inside a LilyFrameView: <lf:Bind> for its values, <lf:Define> for the
// functions it calls. Both work alike for a page in Froglet and for one in HTML, and <lf:Allow> gives a site some of them.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Linq;
using System.Windows.Input;
using Avalonia;
using Avalonia.Data;
using Avalonia.Threading;

namespace LilyFrame.Embed;

/// <summary>Something that a page shares with the application.</summary>
public abstract class PageBinding : AvaloniaObject
{
    /// <summary>The page there is now; none out of a window.</summary>
    private protected Page? Page { get; private set; }

    /// <summary>All that the control shares with its page, this among it.</summary>
    internal IEnumerable<PageBinding> Beside { get; set; } = [];

    internal virtual void Begin(Page page) => Page = page;

    internal virtual void End() => Page = null;

    /// <summary>Taken out of a control whose page goes on: the page has it no more, but what another beside it gives by the
    /// same name.</summary>
    internal virtual void TakeBack()
    {
    }

    /// <summary>Asks something of the page. A wrong name or type is told to the developer: thrown, it would come out of the
    /// view model's own setter.</summary>
    private protected void Ask(Action<Page> ask)
    {
        if (Page == null)
        {
            return;
        }
        try
        {
            ask(Page);
        }
        catch (Exception e) when (e is EmbedException or ArgumentException or OverflowException)
        {
            LilyFrameView.Report(this, e.Message);
        }
    }
}

/// <summary>
/// A value of the page's, bound to one of the application's: <c>&lt;lf:Bind Name="health" Value="{Binding Health}"
/// /&gt;</c>. The application's is given to the page when it starts and at each change, also of an ObservableCollection
/// and of its items that tell their own (INotifyPropertyChanged).
/// </summary>
/// <remarks>
/// The other way, a number, a text, true or false, and a name of an enum come back, unless the Mode is OneWay. (Make it so
/// for what counts, where a site may write it.) A list or a record that the page itself changes does not: hear it with
/// <see cref="PageValues.OnChange"/>.
/// </remarks>
public sealed class Bind : PageBinding
{
    public static readonly StyledProperty<object?> ValueProperty =
        AvaloniaProperty.Register<Bind, object?>(nameof(Value), defaultBindingMode: BindingMode.TwoWay, coerce: OnGiven);

    /// <summary>The list or the object given, and its items: those that tell their changes.</summary>
    private readonly List<object> _parts = [];
    private bool _asked;
    /// <summary>What the application gave last. (With the Mode OneWay, Value may be the page's word instead.)</summary>
    private object? _own;
    /// <summary>The page's word, as JSON, while it is taken.</summary>
    private string? _said;
    /// <summary>The next change of Value is the page's word.</summary>
    private bool _theirs;
    /// <summary>The application took the page's word for its own, and did not give it.</summary>
    private bool _behind;

    /// <summary>The name of the value in the page.</summary>
    public string Name { get; set; } = "";

    /// <summary>What the page has: a number, a text, a list, a record... as <see cref="PageValues"/> says. null when the
    /// page starts is nothing to give: the page keeps its own.</summary>
    public object? Value
    {
        get => GetValue(ValueProperty);
        set => SetValue(ValueProperty, value);
    }

    internal override void Begin(Page page)
    {
        base.Begin(page);
        _behind = false;
        page.ValueChanged += Take;
    }

    internal void Start()
    {
        if (_own != null)
        {
            Give();
        }
    }

    /// <summary>A site's next page is given what the application has now: a value that a page of the site wrote is that
    /// page's alone.</summary>
    internal void Renew()
    {
        if (_behind)
        {
            Give();
        }
    }

    internal override void End()
    {
        Page!.ValueChanged -= Take;
        Follow(null);
        base.End();
    }

    protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
    {
        base.OnPropertyChanged(change);
        if (change.Property == ValueProperty)
        {
            if (_theirs)
            {
                _theirs = false;
                return;
            }
            _own = Value;
            Give();
        }
    }

    /// <summary>A value on its way in. One of the application's is given to the page also when Value is the same already,
    /// from the page, and no change is told.</summary>
    private static object? OnGiven(AvaloniaObject sender, object? value)
    {
        var bind = (Bind)sender;
        if (!bind._theirs && Equals(value, bind.Value) && !Equals(value, bind._own))
        {
            bind._own = value;
            bind.Give();
        }
        return value;
    }

    private void Take(string name, string json)
    {
        if (name == Name && json is not ['[' or '{', ..])
        {
            Json said = Json.Parse(json);
            _said = said.ToString();
            _theirs = true;
            try
            {
                SetCurrentValue(ValueProperty, said.To<object?>());
            }
            catch (Exception e)
            {
                // (Avalonia throws for a name that an enum does not have. Let out, a page's word would end the application.)
                LilyFrameView.Report(this, $"{Name}: {e.Message}");
            }
            finally
            {
                _theirs = false;
                _said = null;
            }
        }
    }

    private void Give()
    {
        _asked = false;
        if (Page != null)
        {
            Follow(_own);
            Ask(page =>
            {
                string json = PageValues.ToJson(_own);
                // What the page said is not given back to it: a threaded one may have changed it again meanwhile.
                _behind = json == _said;
                if (!_behind)
                {
                    page.SetJson(Name, json);
                }
            });
        }
    }

    /// <summary>Hears what changes inside the value, for as long as the page is there.</summary>
    private void Follow(object? value)
    {
        foreach (object part in _parts)
        {
            if (part is INotifyCollectionChanged list)
            {
                list.CollectionChanged -= OnPartChanged;
            }
            if (part is INotifyPropertyChanged item)
            {
                item.PropertyChanged -= OnPartChanged;
            }
        }
        _parts.Clear();
        if (value is null or string)
        {
            return;
        }
        _parts.Add(value);
        if (value is IEnumerable items)
        {
            _parts.AddRange(items.OfType<INotifyPropertyChanged>());
        }
        foreach (object part in _parts)
        {
            if (part is INotifyCollectionChanged list)
            {
                list.CollectionChanged += OnPartChanged;
            }
            if (part is INotifyPropertyChanged item)
            {
                item.PropertyChanged += OnPartChanged;
            }
        }
    }

    /// <summary>However many changes the application makes in one go, the page is given the list once.</summary>
    private void OnPartChanged(object? sender, EventArgs e)
    {
        if (!_asked)
        {
            _asked = true;
            Dispatcher.UIThread.Post(Give);
        }
    }
}

/// <summary>
/// A function of the application's that the page calls by its name: an `extern "app" fun` of Froglet's, a data-call or
/// lilyframe.app in HTML. Give one of its two properties.
/// </summary>
public sealed class Define : PageBinding
{
    public static readonly StyledProperty<ICommand?> CommandProperty =
        AvaloniaProperty.Register<Define, ICommand?>(nameof(Command));

    public static readonly StyledProperty<Delegate?> FunctionProperty =
        AvaloniaProperty.Register<Define, Delegate?>(nameof(Function));

    /// <summary>The name of the function in the page.</summary>
    public string Name { get; set; } = "";

    /// <summary>
    /// For what answers nothing: <c>Command="{Binding Use}"</c>, a command or a method. Its parameter is what the page
    /// gives: one value, a list of several, or null. It runs on Avalonia's thread, after the page's turn: it may close the
    /// window or show a dialog. (By then the page may have left, or its <see cref="Allow"/> be gone.)
    /// </summary>
    public ICommand? Command
    {
        get => GetValue(CommandProperty);
        set => SetValue(CommandProperty, value);
    }

    /// <summary>
    /// For what has an answer: <c>Function="{Binding PriceOf}"</c>, a method, whose parameters and result are converted as
    /// <see cref="PageValues"/> says. It runs inside the page's turn: on Avalonia's thread, or on the library's with
    /// <see cref="LilyFrameView.IsThreaded"/>. What it throws is an error in the page.
    /// </summary>
    public Delegate? Function
    {
        get => GetValue(FunctionProperty);
        set => SetValue(FunctionProperty, value);
    }

    internal override void Begin(Page page)
    {
        base.Begin(page);
        Give();
    }

    protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
    {
        base.OnPropertyChanged(change);
        if (change.Property == FunctionProperty)
        {
            Give();
        }
    }

    internal override void TakeBack()
    {
        if (Beside.OfType<Define>().LastOrDefault(one => one != this && one.Name == Name) is { } other)
        {
            other.Give();
            return;
        }
        Ask(page => page.DefineJson(Name, null));
    }

    private void Give() => Ask(page =>
    {
        if (Function is { } function)
        {
            page.Define(Name, function);
        }
        else
        {
            page.DefineJson(Name, arguments =>
            {
                Dispatcher.UIThread.Post(() => Execute(arguments));
                return "null";
            });
        }
    });

    private void Execute(string arguments)
    {
        if (Command is not { } command)
        {
            LilyFrameView.Report(this, $"the page calls {Name}: its Define has neither a Command nor a Function");
            return;
        }
        IReadOnlyList<Json> given = Json.Parse(arguments).Items;
        object? parameter = given.Count switch
        {
            0 => null,
            1 => given[0].To<object?>(),
            _ => given.Select(one => one.To<object?>()).ToList(),
        };
        if (command.CanExecute(parameter))
        {
            command.Execute(parameter);
        }
    }
}

/// <summary>
/// A site that the control is bound to: <c>&lt;lf:Allow Origin="https://docs.example.com" Functions="buy search"
/// Values="gold" /&gt;</c>. Its pages have what is named here of the <see cref="Define"/> and the <see cref="Bind"/> beside
/// it, with messages and styles; any other site has nothing. What to be careful of: <see cref="Page.Allow"/>.
/// </summary>
public sealed class Allow : PageBinding
{
    public static readonly StyledProperty<string?> OriginProperty =
        AvaloniaProperty.Register<Allow, string?>(nameof(Origin));

    public static readonly StyledProperty<string?> FunctionsProperty =
        AvaloniaProperty.Register<Allow, string?>(nameof(Functions));

    public static readonly StyledProperty<string?> ValuesProperty =
        AvaloniaProperty.Register<Allow, string?>(nameof(Values));

    /// <summary>"https://docs.example.com", or "https://*.example.com" for all that is under it.</summary>
    public string? Origin
    {
        get => GetValue(OriginProperty);
        set => SetValue(OriginProperty, value);
    }

    /// <summary>The names of the functions it may call, with a space between.</summary>
    public string? Functions
    {
        get => GetValue(FunctionsProperty);
        set => SetValue(FunctionsProperty, value);
    }

    /// <summary>The names of the values it is given, and may write, with a space between.</summary>
    public string? Values
    {
        get => GetValue(ValuesProperty);
        set => SetValue(ValuesProperty, value);
    }

    internal override void Begin(Page page)
    {
        base.Begin(page);
        Give();
    }

    protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
    {
        base.OnPropertyChanged(change);
        if (change.Property == OriginProperty)
        {
            TakeBack(change.GetOldValue<string?>());
        }
        Give();
    }

    internal override void TakeBack() => TakeBack(Origin);

    private void Give() => Tell(Origin, (page, origin) => page.Allow(origin, Names(Functions), Names(Values)));

    private void TakeBack(string? origin)
    {
        if (Beside.OfType<Allow>().LastOrDefault(one => one != this
            && string.Equals(one.Origin, origin, StringComparison.OrdinalIgnoreCase)) is { } other)
        {
            other.Give();
            return;
        }
        Tell(origin, (page, site) => page.Disallow(site));
    }

    // (Where no page of the web is shown, LoadFailed says so of the address.)
    private void Tell(string? origin, Action<Page, string> tell)
    {
        if (Page != null && !string.IsNullOrEmpty(origin) && Library.Machine.Web)
        {
            Ask(page => tell(page, origin));
        }
    }

    private static string[] Names(string? names) =>
        (names ?? "").Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
}
