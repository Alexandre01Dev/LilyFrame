// What a page shares with a view model, written inside a LilyFrameView: <lf:Bind> for its values, <lf:Define> for the
// functions it calls. Both work alike for a page in Froglet and for one in HTML.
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

/// <summary>Something that a page shares with the application, by the name it has in the page.</summary>
public abstract class PageBinding : AvaloniaObject
{
    public string Name { get; set; } = "";

    /// <summary>The page there is now; none out of a window.</summary>
    private protected Page? Page { get; private set; }

    internal virtual void Begin(Page page) => Page = page;

    internal virtual void End() => Page = null;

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
/// The other way, a number, a text, true or false, and a name of an enum come back, unless the Mode is OneWay. A list or a
/// record that the page itself changes does not: hear it with <see cref="PageValues.OnChange"/>.
/// </remarks>
public sealed class Bind : PageBinding
{
    public static readonly StyledProperty<object?> ValueProperty =
        AvaloniaProperty.Register<Bind, object?>(nameof(Value), defaultBindingMode: BindingMode.TwoWay);

    /// <summary>The list or the object given, and its items: those that tell their changes.</summary>
    private readonly List<object> _parts = [];
    private bool _asked;
    /// <summary>The JSON that the page said last, unless the application gave another since.</summary>
    private string? _taken;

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
        _taken = null;
        page.ValueChanged += Take;
    }

    internal void Start()
    {
        if (Value != null)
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
            Give();
        }
    }

    private void Take(string name, string json)
    {
        if (name == Name && json is not ['[' or '{', ..])
        {
            Json said = Json.Parse(json);
            _taken = said.ToString();
            SetCurrentValue(ValueProperty, said.To<object?>());
        }
    }

    private void Give()
    {
        _asked = false;
        if (Page != null)
        {
            Follow(Value);
            Ask(page =>
            {
                string json = PageValues.ToJson(Value);
                // What the page said is not given back to it: a threaded one may have changed it again meanwhile.
                if (json != _taken)
                {
                    _taken = null;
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

    /// <summary>
    /// For what answers nothing: <c>Command="{Binding Use}"</c>, a command or a method. Its parameter is what the page
    /// gives: one value, a list of several, or null. It runs on Avalonia's thread, after the page's turn: it may close the
    /// window or show a dialog.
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

    /// <summary>Taken out of a control whose page goes on: the page has the function no more.</summary>
    internal void TakeBack() => Ask(page => page.DefineJson(Name, null));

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
