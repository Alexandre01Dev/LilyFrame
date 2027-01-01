// LilyFrame in C#: a page or a script of the application's own, bound to it: values, functions and styles by name.
//
// The second file of the binding, beside LilyFrameEmbed.cs and under the same rules. Page and Script move JSON;
// PageValues gives them C#'s own values, by reflection; Json and JsonWriter read and write JSON without it.
#nullable enable

using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace LilyFrame.Embed
{
    /// <summary>
    /// A page of the application's own, bound to it: a .fletx file with its .moss styles, an .html file, or a folder.
    /// It is a <see cref="View"/> that also has the page's values, functions and styles. Or a page of the web, by its
    /// address: it is bound to what <see cref="Allow"/> names for its site, and to nothing else.
    /// </summary>
    /// <remarks>
    /// A wrong name or a wrong type is an <see cref="EmbedException"/> at the call, for a Froglet page. The members
    /// here take JSON; <see cref="PageValues"/> has the same with C#'s own values. What the page changed is told from
    /// inside Update, Poll, the waits and the calls into the page, on their thread; but a threaded page that is called from
    /// another thread than the one that polls leaves it to that one. To an application that polls, a page of the web tells
    /// it from Poll alone, in turn with its address: so the application knows whose page it speaks to.
    /// </remarks>
    public class Page : View
    {
        private const int OPENING = 60_000;
        private const int ANSWER = 10_000;
        /// <summary>The characters of the events kept: a site may say eight million at a time.</summary>
        private const int KEPT_TEXT = 16 * 1024 * 1024;
        /// <summary>How the origin that stands for all the sites under a name begins.</summary>
        private const string UNDER = "https://*";

        private static readonly Native.Function ON_CALL = OnCall;

        private readonly Action<string>? _report;
        /// <summary>What was read ahead of the application's Poll, each with the site that said it: "" for a page of its own.
        /// Its lock is also that of the two after it.</summary>
        private readonly Queue<(PageEvent Event, string Site)> _said = new Queue<(PageEvent, string)>();
        private long _saidText;
        private readonly Dictionary<string, (string[] Functions, string[] Values)> _allowed =
            new Dictionary<string, (string[], string[])>();
        /// <summary>The site of the last address read ahead.</summary>
        private string _site = "";
        private readonly Dictionary<string, Func<string, Task<string>>> _functions =
            new Dictionary<string, Func<string, Task<string>>>();
        /// <summary>Who waits for the answer of a call; nobody any more, when it came too late.</summary>
        private readonly Dictionary<uint, TaskCompletionSource<string>?> _calls =
            new Dictionary<uint, TaskCompletionSource<string>?>();
        private string? _reported;
        /// <summary>The thread that polls, by its number.</summary>
        private volatile int _hears;

        /// <summary>A view without a page yet: <see cref="Show"/>.</summary>
        public Page(ViewOptions options) : base(options)
        {
            _report = options.Watch ? options.Report ?? Print : null;
        }

        /// <summary>The page of a file or a folder, loaded; one of Froglet's is built first when it changed.</summary>
        /// <param name="path">"ui/hud.fletx", "ui/menu.html", or a folder with an app.fletx, index.fletx or
        /// index.html. Or an address, "https://example.com".</param>
        /// <param name="options">None: 800 by 600, at scale 1.</param>
        /// <param name="milliseconds">How long it may take.</param>
        /// <exception cref="EmbedException">Why it is not there: for a mistake in it, the file, the line and the
        /// column. <see cref="Status.Unsupported"/>: no page of the web is shown here, and what is missing.</exception>
        public static Page Open(string path, ViewOptions? options = null, int milliseconds = OPENING) =>
            Started(new Page(options ?? new ViewOptions()), page => page.Show(path), milliseconds);

        /// <summary>The same from texts, the page first: ("hud.fletx", "..."), ("hud.moss", "...").</summary>
        public static Page FromSources(ViewOptions options, params (string Name, string Text)[] files) =>
            Started(new Page(options), page => page.ShowSources(files), OPENING);

        /// <summary>Shows another page in this one's place, at its next turns. The functions stay defined.</summary>
        /// <remarks>How it went, for the last one asked for, is told later: <see cref="EventKind.Loaded"/> or
        /// <see cref="EventKind.LoadFailed"/>. What is set or called meanwhile waits for it; what was set before is forgotten.
        /// When it does not come, the page there stays, with all of it.</remarks>
        public void Show(string path)
        {
            Did(Native.lfe_view_open(Handle, Utf8.Name(IsAddress(path) ? path : Path.GetFullPath(path))));
            Left();
        }

        /// <summary>Whether <see cref="Show"/> takes a text for an address of the web, and not for a path: it begins with
        /// https:// or http://.</summary>
        public static bool IsAddress(string text) =>
            text.StartsWith("https://", StringComparison.OrdinalIgnoreCase)
            || text.StartsWith("http://", StringComparison.OrdinalIgnoreCase);

        /// <summary>The same from texts, the page first.</summary>
        public void ShowSources(params (string Name, string Text)[] files)
        {
            var sources = new Native.Source[files.Length];
            var pins = new List<GCHandle>();
            IntPtr Pin(byte[] bytes)
            {
                pins.Add(GCHandle.Alloc(bytes, GCHandleType.Pinned));
                return pins[pins.Count - 1].AddrOfPinnedObject();
            }
            try
            {
                for (int i = 0; i < files.Length; i++)
                {
                    byte[] text = Encoding.UTF8.GetBytes(files[i].Text);
                    sources[i].Name = Pin(Utf8.Name(files[i].Name)!);
                    sources[i].Text = Pin(text);
                    sources[i].Length = (uint)text.Length;
                }
                Did(Native.lfe_view_open_sources(Handle, sources, (uint)sources.Length));
                Left();
            }
            finally
            {
                pins.ForEach(pin => pin.Free());
            }
        }

        public override void Dispose()
        {
            base.Dispose();
            lock (_said)
            {
                _said.Clear();
                _saidText = 0;
            }
            TaskCompletionSource<string>?[] calls;
            lock (_calls)
            {
                calls = _calls.Values.ToArray();
                _calls.Clear();
            }
            Array.ForEach(calls, call => call?.TrySetCanceled());
        }

        // ---- Values. ----

        /// <summary>The page changed a value: its name and its JSON. What the application sets is not told.</summary>
        public event Action<string, string>? ValueChanged;

        public void Set(string name, long value) => Did(Native.lfe_view_set_int(Handle, Utf8.Key(name), value));

        // (Without these two, C# takes a ulong for a double, which loses its digits, and a char for its number.)

        /// <exception cref="OverflowException">It is past what a page's Int holds, <see cref="long.MaxValue"/>.</exception>
        public void Set(string name, ulong value) => Set(name, checked((long)value));

        public void Set(string name, char value) => Set(name, value.ToString());

        public void Set(string name, double value) => Did(Native.lfe_view_set_number(Handle, Utf8.Key(name), value));

        public void Set(string name, bool value) =>
            Did(Native.lfe_view_set_bool(Handle, Utf8.Key(name), value ? 1u : 0));

        public void Set(string name, string? value)
        {
            if (value == null)
            {
                SetJson(name, "null");
                return;
            }
            byte[] text = Utf8.Bytes(value, out uint length);
            Did(Native.lfe_view_set_text(Handle, Utf8.Key(name), text, length));
        }

        public void SetJson(string name, string json)
        {
            byte[] text = Utf8.Bytes(json, out uint length);
            Did(Native.lfe_view_set(Handle, Utf8.Key(name), text, length));
        }

        /// <summary>The last value, the application's or the page's.</summary>
        public string GetJson(string name) =>
            Read((byte[] json, out uint length) =>
                Native.lfe_view_get(Handle, Utf8.Key(name), json, (uint)json.Length, out length))
            ?? throw new EmbedException(Status.Nothing, $"{name} has no value yet");

        // ---- Functions. ----

        /// <summary>Calls a function of the page's and waits for its answer. The page has its turns meanwhile, on this
        /// thread unless it is threaded.</summary>
        /// <param name="function">An `export fun` of Froglet's, or what lilyframe.provide gives.</param>
        /// <param name="arguments">A JSON array: "[10]".</param>
        /// <param name="milliseconds">How long it may take.</param>
        /// <exception cref="EmbedException"><see cref="Status.CallFailed"/>: it failed, and why;
        /// <see cref="Status.Timeout"/>; <see cref="Status.Busy"/>: this is inside a function the page is calling,
        /// which can <see cref="SendJson"/>.</exception>
        public string CallJson(string function, string arguments, int milliseconds = ANSWER)
        {
            byte[] text = Utf8.Bytes(arguments, out uint length);
            Did(Native.lfe_view_call(Handle, Utf8.Key(function), text, length, out uint call));
            return Awaited(call, function, milliseconds);
        }

        /// <summary>Waits here for the answer of a call.</summary>
        private string Awaited(uint call, string name, int milliseconds)
        {
            string? answer;
            try
            {
                answer = Answer(call, checked((uint)milliseconds));
            }
            catch (EmbedException e) when (e.Status != Status.CallFailed)
            {
                GiveUp(call);
                throw;
            }
            if (answer == null)
            {
                GiveUp(call);
            }
            // (A threaded page may be called from any thread: the others leave what it changed to the one that polls.)
            if (!Threaded || _hears == Environment.CurrentManagedThreadId)
            {
                Hear();
            }
            return answer
                ?? throw new EmbedException(Status.Timeout, $"{name} did not answer in {milliseconds} ms");
        }

        /// <summary>Calls a function of the page's; its answer comes with the page's next turns. For a function that
        /// itself waits for something of the application's thread, which <see cref="CallJson"/> would hold.</summary>
        public Task<string> CallJsonAsync(string function, string arguments)
        {
            byte[] text = Utf8.Bytes(arguments, out uint length);
            // Held over the call: a threaded page may answer before its number is known here.
            lock (_calls)
            {
                Did(Native.lfe_view_call(Handle, Utf8.Key(function), text, length, out uint call));
                return Answered(call);
            }
        }

        private Task<string> Answered(uint call)
        {
            var answer = new TaskCompletionSource<string>();
            _calls.Add(call, answer);
            return answer.Task;
        }

        /// <summary>Calls a function of the page's without waiting. A failure is told on its console.</summary>
        public void SendJson(string function, string arguments)
        {
            byte[] text = Utf8.Bytes(arguments, out uint length);
            Did(Native.lfe_view_call(Handle, Utf8.Key(function), text, length, IntPtr.Zero));
        }

        /// <summary>
        /// Gives the page a function by its name: an `extern "app" fun` of Froglet's, lilyframe.app in JavaScript. It
        /// serves every page this view shows.
        /// </summary>
        /// <param name="name">Its name in the page.</param>
        /// <param name="function">
        /// From a JSON array to JSON. It runs inside the page's turn: on the thread that updates the page, or on the
        /// library's when it is threaded. What it throws is an error in the page. None takes it back: it is not running
        /// any more when this returns.
        /// </param>
        public void DefineJson(string name, Func<string, string>? function)
        {
            if (function != null)
            {
                DefineJsonAsync(name, arguments => Task.FromResult(function(arguments)));
                return;
            }
            Did(Native.lfe_view_define(Handle, Utf8.Key(name), null, IntPtr.Zero));
            lock (_functions)
            {
                _functions.Remove(name);
            }
        }

        /// <summary>The same for a function that may answer later, from any thread. A page that waits for it, as for an
        /// `extern "app" fun` with a result, gets an error when the answer is not there yet.</summary>
        public void DefineJsonAsync(string name, Func<string, Task<string>> function)
        {
            lock (_functions)
            {
                _functions[name] = function;
            }
            Did(Native.lfe_view_define(Handle, Utf8.Key(name), ON_CALL, Self));
        }

        /// <summary>Answers a call that nothing defines, by the Value of its <see cref="EventKind.Call"/>.</summary>
        /// <returns>False when nobody waits for it: the page left, or has its answer.</returns>
        public bool AnswerJson(int ask, string json)
        {
            byte[] text = Utf8.Bytes(json, out uint length);
            Status status = Native.lfe_view_answer(Handle, (uint)ask, text, length, null);
            if (status != Status.InvalidArgument)
            {
                return Did(status);
            }
            EmbedException why = EmbedException.Last(status);
            // (When it waits still, what is wrong is the answer.)
            return AnswerError(ask, why.Message) ? throw why : false;
        }

        /// <summary>The same with an error, thrown where the page called.</summary>
        public bool AnswerError(int ask, string why)
        {
            Status status = Native.lfe_view_answer(Handle, (uint)ask, null, 0, Utf8.Name(Sentence(why)));
            return status != Status.InvalidArgument && Did(status);
        }

        // ---- A page of the web. ----

        /// <summary>
        /// Binds a site to the application: its pages have the lilyframe object of an own page for what is named here, for
        /// messages and for styles, and any other site has nothing. It counts for the page there and for those to come;
        /// the last call for a site counts.
        /// </summary>
        /// <param name="origin">"https://docs.example.com", "http://localhost:5173", or "https://*.example.com" for all
        /// that is under it.</param>
        /// <param name="functions">The names of functions it may call, of those that DefineJson and Define give.</param>
        /// <param name="values">The names of values it is given, and may write. <see cref="ValueChanged"/> tells what it
        /// writes, and <see cref="GetJson"/> reads that while its page is there; its next page is given what the
        /// application set.</param>
        /// <remarks>Any script that the site loads speaks for it: give it small functions, and check what they are given.
        /// Of one that fails it is told no more than that; why is an <see cref="EventKind.Console"/>.</remarks>
        /// <exception cref="EmbedException"><see cref="Status.InvalidArgument"/>: that is no site, or no name;
        /// <see cref="Status.Unsupported"/>: no page of the web is shown here; <see cref="Status.Busy"/>: done, but a
        /// function taken back still runs on another thread, and this one runs a function too.</exception>
        public void Allow(string origin, IEnumerable<string>? functions = null, IEnumerable<string>? values = null) =>
            Give(origin, (Names(functions), Names(values)));

        /// <summary>Takes back all that <see cref="Allow"/> gave a site: once this returns, nothing it says comes and no
        /// function runs for it. (One that runs on another thread is waited for, here as in every call that takes something
        /// back: hold no lock that it wants.)</summary>
        public void Disallow(string origin) => Give(origin, null);

        private void Give(string origin, (string[] Functions, string[] Values)? given)
        {
            Status status = Native.lfe_view_allow(Handle, Utf8.Name(origin), Listed(given?.Functions),
                Listed(given?.Values));
            if (status is Status.Ok or Status.Busy)
            {
                List<int> asked;
                lock (_said)
                {
                    _allowed.Remove(SiteOf(origin));
                    if (given != null)
                    {
                        _allowed.Add(SiteOf(origin), given.Value);
                    }
                    asked = Drop((said, site) => IsOfASite(said, site) && !IsGiven(said, site));
                }
                byte[]? why = Utf8.Name("the application does not allow it any more");
                asked.ForEach(ask => Native.lfe_view_answer(Handle, (uint)ask, null, 0, why));
            }
            Did(status);
        }

        /// <summary>The site an address or an origin is of, written in one way. (A star is no name to Uri.)</summary>
        private static string SiteOf(string address)
        {
            string star = address.StartsWith(UNDER + ".", StringComparison.OrdinalIgnoreCase) ? "*." : "";
            return Uri.TryCreate(address.Replace("://*.", "://"), UriKind.Absolute, out Uri? one)
                ? $"{one.Scheme}://{star}{one.Host.TrimEnd('.')}:{one.Port}" : address;
        }

        /// <summary>Whether a site is still given what it said: by its own name, else by the longest it is under.</summary>
        private bool IsGiven(in PageEvent said, string site)
        {
            if (!_allowed.TryGetValue(site, out (string[] Functions, string[] Values) given))
            {
                string? under = _allowed.Keys.Where(name => name.StartsWith(UNDER, StringComparison.Ordinal)
                        && site.StartsWith("https://", StringComparison.Ordinal)
                        && site.EndsWith(name.Substring(UNDER.Length), StringComparison.Ordinal))
                    .OrderBy(name => name.Length).LastOrDefault();
                if (under == null)
                {
                    return false;
                }
                given = _allowed[under];
            }
            return said.Kind == EventKind.Message
                || (said.Kind == EventKind.Value ? given.Values : given.Functions).Contains(said.Text.Split('=')[0]);
        }

        /// <summary>The names of a list. (The library's has a space between two: one with a space in it would be two.)</summary>
        private static string[] Names(IEnumerable<string>? names)
        {
            string[] all = names?.ToArray() ?? Array.Empty<string>();
            string? wrong = Array.Find(all, name => name == "" || name.Any(char.IsWhiteSpace));
            return wrong == null ? all : throw new EmbedException(Status.InvalidArgument, $"no name: \"{wrong}\"");
        }

        private static byte[]? Listed(string[]? names) => names == null ? null : Utf8.Name(string.Join(" ", names));

        /// <summary>Runs JavaScript in the page of the web there, and waits for its last value as <see cref="CallJson"/>
        /// does. No <see cref="Allow"/> is needed.</summary>
        /// <param name="script">The page can read it.</param>
        /// <param name="origin">The site it is for, as in <see cref="Allow"/>: in a page of another it is not run. None:
        /// whatever page is there.</param>
        /// <param name="milliseconds">How long it may take.</param>
        /// <returns>JSON, as untrue as the site wants.</returns>
        /// <exception cref="EmbedException"><see cref="Status.Nothing"/>: no page of that site is there;
        /// <see cref="Status.CallFailed"/>: it failed, and why; <see cref="Status.Timeout"/>.</exception>
        public string RunJson(string script, string? origin = null, int milliseconds = ANSWER) =>
            Awaited(Ran(script, origin), "the script", milliseconds);

        /// <summary>The same; its answer comes with the page's next turns, as that of <see cref="CallJsonAsync"/>.</summary>
        public Task<string> RunJsonAsync(string script, string? origin = null)
        {
            lock (_calls)
            {
                return Answered(Ran(script, origin));
            }
        }

        private uint Ran(string script, string? origin)
        {
            byte[] text = Utf8.Bytes(script, out uint length);
            Status status = Native.lfe_view_run(Handle, Utf8.Name(origin), text, length, out uint call);
            return Did(status) ? call : throw EmbedException.Last(status);
        }

        // ---- Styles, and what the page is. ----

        /// <summary>Changes a MOSS token ("color.accent") or a CSS custom property ("--accent") while the page runs; ""
        /// gives it back its own value.</summary>
        public void SetStyle(string name, string value) =>
            Did(Native.lfe_view_style(Handle, Utf8.Key(name), Utf8.Name(value)));

        /// <summary>What a Froglet page shares: values, functions, types and styles. IsNull for another page.</summary>
        public Json Describe() =>
            Json.Parse(Read((byte[] json, out uint length) =>
                Native.lfe_view_describe(Handle, json, (uint)json.Length, out length)) ?? "null");

        // ---- The view's own calls, which also hear what the page says. ----

        public override bool Update(out double next)
        {
            bool drawn = base.Update(out next);
            Hear();
            return drawn;
        }

        public override bool Poll(out PageEvent pageEvent)
        {
            _hears = Environment.CurrentManagedThreadId;
            while (true)
            {
                lock (_said)
                {
                    if (_said.Count > 0)
                    {
                        pageEvent = Kept().Event;
                        return true;
                    }
                }
                if (!Take(out pageEvent))
                {
                    return false;
                }
                if (pageEvent.Kind != EventKind.Return)
                {
                    Tell(pageEvent);
                    return true;
                }
                // (Who waited for it may make a call now, which reads on: what that kept comes before the library's next.)
                Returned((uint)pageEvent.Value);
                if (Ended)
                {
                    pageEvent = default;
                    return false;
                }
            }
        }

        public override bool WaitLoaded(int milliseconds)
        {
            try
            {
                return base.WaitLoaded(milliseconds);
            }
            finally
            {
                Hear();
            }
        }

        public override bool WaitIdle(int milliseconds)
        {
            try
            {
                return base.WaitIdle(milliseconds);
            }
            finally
            {
                Hear();
            }
        }

        // ---- Inside. ----

        private protected static T Started<T>(T page, Action<T> show, int milliseconds) where T : Page
        {
            try
            {
                show(page);
                return page.WaitLoaded(milliseconds) ? page
                    : throw new EmbedException(Status.Timeout, $"the page was not there in {milliseconds} ms");
            }
            catch
            {
                page.Dispose();
                throw;
            }
        }

        /// <summary>
        /// Tells what the page said to who asked for it, and keeps it for Poll. When the application polls, this stops at the
        /// address of a page of the web, and leaves what that page says to Poll: else the application would speak to a page
        /// that it has not heard of.
        /// </summary>
        private void Hear()
        {
            while (!Ended)
            {
                bool polls = _hears != 0;
                PageEvent said;
                // (Taken and kept at once: what is taken back meanwhile finds it here, or in the library.)
                lock (_said)
                {
                    if (polls && Address != "" || !Take(out said, butAddress: polls))
                    {
                        return;
                    }
                    if (said.Kind != EventKind.Return)
                    {
                        Keep(said);
                    }
                }
                if (said.Kind == EventKind.Return)
                {
                    Returned((uint)said.Value);
                }
                else
                {
                    Tell(said);
                }
            }
        }

        private void Keep(in PageEvent said)
        {
            if (said.Kind == EventKind.Address)
            {
                // (A page that moves inside itself tells its address too: what it said stays.)
                string site = SiteOf(said.Text);
                if (site != _site)
                {
                    Drop((kept, of) => IsOfASite(kept, of) || of != "" && kept.Kind == EventKind.Address);
                }
                _site = site;
            }
            while (_said.Count == KEPT || _said.Count > 0 && _saidText + said.Text.Length > KEPT_TEXT)
            {
                Kept();
            }
            _said.Enqueue((said, Address == "" ? "" : _site));
            _saidText += said.Text.Length;
        }

        /// <summary>The oldest that is kept, and is no more.</summary>
        private (PageEvent Event, string Site) Kept()
        {
            (PageEvent Event, string Site) one = _said.Dequeue();
            _saidText -= one.Event.Text.Length;
            return one;
        }

        private void Tell(in PageEvent said)
        {
            int end = said.Kind == EventKind.Value ? said.Text.IndexOf('=') : -1;
            if (end > 0)
            {
                ValueChanged?.Invoke(said.Text.Substring(0, end), said.Text.Substring(end + 1));
            }
            else if (said.Kind == EventKind.Dead)
            {
                uint[] calls;
                lock (_calls)
                {
                    calls = _calls.Keys.ToArray();
                }
                Array.ForEach(calls, Returned);
            }
            Report(said);
        }

        private protected override void Left()
        {
            lock (_said)
            {
                Drop(IsOfASite);
            }
        }

        private static bool IsOfASite(PageEvent said, string site) =>
            site != "" && said.Kind is EventKind.Message or EventKind.Value or EventKind.Call;

        /// <summary>Drops some of what was read ahead of Poll. The calls among it, by the numbers of their answers.</summary>
        private List<int> Drop(Func<PageEvent, string, bool> isGone)
        {
            var asked = new List<int>();
            for (int left = _said.Count; left > 0; left--)
            {
                (PageEvent Event, string Site) one = Kept();
                if (!isGone(one.Event, one.Site))
                {
                    _said.Enqueue(one);
                    _saidText += one.Event.Text.Length;
                }
                else if (one.Event.Kind == EventKind.Call && one.Event.Value != 0)
                {
                    asked.Add(one.Event.Value);
                }
            }
            return asked;
        }

        /// <summary>The answer of a call is there, or never will be.</summary>
        private void Returned(uint call)
        {
            TaskCompletionSource<string>? waiting;
            lock (_calls)
            {
                if (!_calls.TryGetValue(call, out waiting))
                {
                    return;
                }
                _calls.Remove(call);
            }
            try
            {
                string? answer = Answer(call, 0);
                waiting?.TrySetResult(answer ?? "null");
            }
            catch (EmbedException e)
            {
                waiting?.TrySetException(e);
            }
        }

        private string? Answer(uint call, uint milliseconds) => Read((byte[] json, out uint length) =>
            Native.lfe_view_result(Handle, call, milliseconds, json, (uint)json.Length, out length));

        /// <summary>The library keeps an answer until it is taken: this one will be, and dropped.</summary>
        private void GiveUp(uint call)
        {
            lock (_calls)
            {
                _calls[call] = null;
            }
        }

        private delegate Status Reader(byte[] text, out uint length);

        /// <summary>A text the library writes, whatever its length; none when there is none.</summary>
        private string? Read(Reader read)
        {
            byte[] text = Utf8.Buffer(0);
            while (true)
            {
                Status status = read(text, out uint length);
                if (status == Status.BufferTooSmall)
                {
                    text = Utf8.Buffer(checked((int)length + 1));
                    continue;
                }
                return Did(status) ? Encoding.UTF8.GetString(text, 0, checked((int)length)) : null;
            }
        }

#if UNITY_5_3_OR_NEWER
        [AOT.MonoPInvokeCallback(typeof(Native.Function))]
#endif
        private static void OnCall(IntPtr context, IntPtr name, IntPtr arguments, uint length, IntPtr reply)
        {
            // No exception may cross the library's own frames: it is the page's error.
            try
            {
                Page page = GCHandle.FromIntPtr(context).Target as Page
                    ?? throw new ObjectDisposedException(nameof(Page));
                Func<string, Task<string>> function;
                lock (page._functions)
                {
                    function = page._functions[Utf8.Read(name)];
                }
                Task<string> answer = function(Utf8.Read(arguments, length));
                if (answer.IsCompleted)
                {
                    byte[] json = Utf8.Bytes(answer.GetAwaiter().GetResult() ?? "null", out uint size);
                    page.Did(Native.lfe_reply_json(reply, json, size));
                    return;
                }
                page.Did(Native.lfe_reply_later(reply, out uint ask));
                answer.ContinueWith(done => page.AnswerLater((int)ask, done), CancellationToken.None,
                    TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
            }
            catch (Exception e)
            {
                Native.lfe_reply_error(reply, Utf8.Name(Sentence(e)));
            }
        }

        private void AnswerLater(int ask, Task<string> done)
        {
            try
            {
                AnswerJson(ask, done.GetAwaiter().GetResult() ?? "null");
            }
            catch (Exception e)
            {
                // (The view may be closed by now: there is no one to tell.)
                Native.lfe_view_answer(Handle, (uint)ask, null, 0, Utf8.Name(Sentence(e)));
            }
        }

        private static string Sentence(Exception e)
        {
            string message;
            try
            {
                message = e.Message;
            }
            catch (Exception)
            {
                // A Message can be the application's own code, and what it throws would cross the library's frames.
                message = "its Message throws too";
            }
            return Sentence($"{e.GetType().Name}: {message}");
        }

        /// <summary>An error's text as the library takes it: without a NUL, and not without an end.</summary>
        private static string Sentence(string why)
        {
            const int MOST = 4000;
            if (why.Length > MOST)
            {
                why = why.Substring(0, char.IsHighSurrogate(why[MOST - 1]) ? MOST - 1 : MOST);
            }
            return why.Replace('\0', ' ');
        }

        /// <summary>Tells the developer, when the page is watched.</summary>
        internal void Complain(string why) => _report?.Invoke(why);

        /// <summary>Tells the developer of a watched page what is wrong with it, once.</summary>
        private void Report(in PageEvent said)
        {
            if (_report == null)
            {
                return;
            }
            if (said.Kind == EventKind.Diagnostic)
            {
                _reported = Diagnosed(said.Text);
                _report(_reported);
            }
            else if (said.Kind == EventKind.Console && said.Value == 2)
            {
                _reported = said.Text;
                _report(said.Text);
            }
            else if (said.Kind == EventKind.LoadFailed && (_reported == null || !said.Text.Contains(_reported)))
            {
                _report(said.Text);
            }
        }

        /// <summary>"file:line:column: CODE message (help)", as the error of a page that does not open says it.
        /// </summary>
        private static string Diagnosed(string json)
        {
            try
            {
                Json said = Json.Parse(json);
                string Part(string name, string before, string after) =>
                    said[name].IsNull || said[name].AsText() == "" ? "" : before + said[name].AsText() + after;
                string Place(string name) =>
                    said[name].IsNull || said[name].AsInt() == 0 ? "" : ":" + said[name].AsInt();
                return Part("file", "", Place("line") + Place("column") + ": ") + Part("code", "", " ")
                    + Part("message", "", "") + Part("help", " (", ")");
            }
            catch (FormatException)
            {
                return json;
            }
        }

        private static void Print(string text) =>
#if UNITY_5_3_OR_NEWER
            UnityEngine.Debug.LogError(text);
#else
            Console.Error.WriteLine(text);
#endif
    }

    /// <summary>A Froglet script without a page (.flet), for rules, tools and mods: what a <see cref="Page"/> has, but
    /// no picture.</summary>
    public sealed class Script : Page
    {
        /// <summary>A view without a script yet.</summary>
        public Script(ViewOptions? options = null) : base(options ?? new ViewOptions { Width = 1, Height = 1 })
        {
        }

        /// <summary>The script of a file, or of a folder with a main.flet, started; built first when it changed.
        /// </summary>
        /// <exception cref="EmbedException">Why it is not there: for a mistake in it, the file, the line and the
        /// column.</exception>
        public static new Script Open(string path, ViewOptions? options = null, int milliseconds = 60_000) =>
            Started(new Script(options), script => script.Show(path), milliseconds);
    }

    /// <summary>
    /// The page's values and functions with C#'s own values: numbers, texts, enums, lists, dictionaries, records,
    /// classes and anonymous types.
    /// </summary>
    /// <remarks>
    /// A record of the page's is the public fields and properties that make an object: those that can be set, or that
    /// its constructor takes; what is only computed from them is left out. Their names, and those of an enum, start
    /// with a small letter in the page: Count is count. This uses reflection: where that is trimmed (IL2CPP,
    /// NativeAOT), keep the classes given here, or use the JSON members of <see cref="Page"/> with <see cref="Json"/>
    /// and <see cref="JsonWriter"/>.
    /// </remarks>
#if NET7_0_OR_GREATER
    [System.Diagnostics.CodeAnalysis.RequiresUnreferencedCode("It finds the members of a class by reflection.")]
    [System.Diagnostics.CodeAnalysis.RequiresDynamicCode("It makes lists and dictionaries of the types asked for.")]
#endif
    public static class PageValues
    {
        /// <summary>As deep as the library reads.</summary>
        private const int DEPTH = 128;

        /// <summary>Gives the page a value: a list, a record, an enum...</summary>
        public static void Set(this Page page, string name, object? value) => page.SetJson(name, ToJson(value));

        /// <summary>The last value, the application's or the page's. For a T of object: long, double, bool, string,
        /// List&lt;object&gt; or Dictionary&lt;string, object&gt;.</summary>
        public static T Get<T>(this Page page, string name) => Json.Parse(page.GetJson(name)).To<T>();

        /// <summary>Calls <paramref name="listener"/> when the page changes the value. What a page of the web writes that is
        /// no T is not told, but to the developer of a watched page.</summary>
        public static void OnChange<T>(this Page page, string name, Action<T> listener) =>
            page.ValueChanged += (changed, json) =>
            {
                if (changed != name)
                {
                    return;
                }
                T value;
                try
                {
                    value = Json.Parse(json).To<T>();
                }
                catch (Exception e) when (page.Address != "")
                {
                    // (Thrown, it would come out of Poll: a site could end the application's loop.)
                    page.Complain($"{name}: {e.Message}");
                    return;
                }
                listener(value);
            };

        /// <summary>Calls a function of the page's and gives its answer: <see cref="Page.CallJson"/>.</summary>
        public static T Call<T>(this Page page, string function, params object?[]? arguments) =>
            Json.Parse(page.CallJson(function, Packed(arguments))).To<T>();

        public static void Call(this Page page, string function, params object?[]? arguments) =>
            page.CallJson(function, Packed(arguments));

        /// <summary>Its answer comes with the page's next turns: <see cref="Page.CallJsonAsync"/>.</summary>
        public static async Task<T> CallAsync<T>(this Page page, string function, params object?[]? arguments) =>
            Json.Parse(await page.CallJsonAsync(function, Packed(arguments))).To<T>();

        /// <summary>Runs JavaScript in the page of the web there and gives its last value: <see cref="Page.RunJson"/>.
        /// </summary>
        public static T Run<T>(this Page page, string script, string? origin = null) =>
            Json.Parse(page.RunJson(script, origin)).To<T>();

        /// <summary>Its answer comes with the page's next turns: <see cref="Page.RunJsonAsync"/>.</summary>
        public static async Task<T> RunAsync<T>(this Page page, string script, string? origin = null) =>
            Json.Parse(await page.RunJsonAsync(script, origin)).To<T>();

        /// <summary>Calls a function of the page's without waiting. A failure is told on its console.</summary>
        public static void Send(this Page page, string function, params object?[]? arguments) =>
            page.SendJson(function, Packed(arguments));

        /// <summary>
        /// Gives the page a function by its name: a lambda whose parameters have types, or a method. One that returns a
        /// Task answers later. None takes it back. See <see cref="Page.DefineJson"/>.
        /// </summary>
        public static void Define(this Page page, string name, Delegate? function)
        {
            if (function == null)
            {
                page.DefineJson(name, null);
                return;
            }
            MethodInfo invoke = function.GetType().GetMethod("Invoke")!;
            ParameterInfo[] wanted = invoke.GetParameters();
            Type type = invoke.ReturnType;
            if (type.GetMethod("GetAwaiter") != null && !typeof(Task).IsAssignableFrom(type))
            {
                throw new ArgumentException($"{name} returns a {type.Name}: to answer later, return a Task");
            }
            page.DefineJsonAsync(name, json =>
            {
                IReadOnlyList<Json> given = Json.Parse(json).Items;
                if (given.Count != wanted.Length)
                {
                    throw new ArgumentException($"{name} takes {wanted.Length} arguments, not {given.Count}");
                }
                object?[] arguments = wanted.Select((one, i) => Read(given[i], one.ParameterType)).ToArray();
                object? answer = null;
                try
                {
                    answer = function.DynamicInvoke(arguments);
                }
                catch (TargetInvocationException e) when (e.InnerException != null)
                {
                    ExceptionDispatchInfo.Capture(e.InnerException).Throw();
                }
                return answer is Task later ? Later(later, type) : Task.FromResult(ToJson(answer));
            });
        }

        // (C# 9, which Unity has, does not see the type of a lambda without these. A method is given there as
        // page.Define<string>("use", bag.Use).)

        public static void Define(this Page page, string name, Action? function) =>
            Define(page, name, (Delegate?)function);

        public static void Define<T>(this Page page, string name, Action<T> function) =>
            Define(page, name, (Delegate)function);

        public static void Define<T1, T2>(this Page page, string name, Action<T1, T2> function) =>
            Define(page, name, (Delegate)function);

        public static void Define<T1, T2, T3>(this Page page, string name, Action<T1, T2, T3> function) =>
            Define(page, name, (Delegate)function);

        public static void Define<TResult>(this Page page, string name, Func<TResult> function) =>
            Define(page, name, (Delegate)function);

        public static void Define<T, TResult>(this Page page, string name, Func<T, TResult> function) =>
            Define(page, name, (Delegate)function);

        public static void Define<T1, T2, TResult>(this Page page, string name, Func<T1, T2, TResult> function) =>
            Define(page, name, (Delegate)function);

        public static void Define<T1, T2, T3, TResult>(this Page page, string name,
            Func<T1, T2, T3, TResult> function) => Define(page, name, (Delegate)function);

        /// <summary>JSON as a value of C#'s. A <see cref="FormatException"/> when it is of another type.</summary>
        public static T To<T>(this Json json) => (T)Read(json, typeof(T))!;

        // ---- From C# to JSON. ----

        private static string Packed(object?[]? arguments)
        {
            // (null alone, and an array of strings, are one argument: C# takes them for all of them.)
            bool one = arguments == null || arguments.GetType() != typeof(object[]);
            return ToJson(one ? new object?[] { arguments } : arguments);
        }

        /// <summary>A value of C#'s as a page has it.</summary>
        public static string ToJson(object? value)
        {
            var to = new JsonWriter();
            Write(to, value, DEPTH);
            return to.ToString();
        }

        private static void Write(JsonWriter to, object? value, int depth)
        {
            if (depth < 0)
            {
                throw new ArgumentException($"a value nests past {DEPTH} levels: does it hold itself?");
            }
            switch (value)
            {
                case null:
                    to.Null();
                    return;
                case Json json:
                    to.Value(json);
                    return;
                case string or char:
                    to.Text(value.ToString()!);
                    return;
                case bool yes:
                    to.Bool(yes);
                    return;
                case Enum one:
                    to.Text(Small(one.ToString()));
                    return;
                case decimal exact:
                    to.Decimal(exact);
                    return;
                case float or double:
                    to.Float(Convert.ToDouble(value, CultureInfo.InvariantCulture));
                    return;
                case sbyte or byte or short or ushort or int or uint or long or ulong:
                    to.Int(Convert.ToInt64(value, CultureInfo.InvariantCulture));
                    return;
                case IDictionary map:
                    to.StartObject();
                    foreach (DictionaryEntry entry in map)
                    {
                        to.Name(Convert.ToString(entry.Key, CultureInfo.InvariantCulture)!);
                        Write(to, entry.Value, depth - 1);
                    }
                    to.EndObject();
                    return;
                case IEnumerable<KeyValuePair<string, object?>> map:
                    to.StartObject();
                    foreach (KeyValuePair<string, object?> entry in map)
                    {
                        to.Name(entry.Key);
                        Write(to, entry.Value, depth - 1);
                    }
                    to.EndObject();
                    return;
                case IEnumerable list:
                    to.StartList();
                    foreach (object? item in list)
                    {
                        Write(to, item, depth - 1);
                    }
                    to.EndList();
                    return;
                default:
                    to.StartObject();
                    foreach ((string name, MemberInfo member) in ShapeOf(value.GetType()).Members)
                    {
                        to.Name(name);
                        object? held = member is PropertyInfo property
                            ? property.GetValue(value)
                            : ((FieldInfo)member).GetValue(value);
                        Write(to, held, depth - 1);
                    }
                    to.EndObject();
                    return;
            }
        }

        /// <param name="task">What the function returned.</param>
        /// <param name="type">What it says it returns: a Task that says no more may still hold a result of the
        /// compiler's.</param>
        private static async Task<string> Later(Task task, Type type)
        {
            await task.ConfigureAwait(false);
            return ToJson(type.GetProperty("Result")?.GetValue(task));
        }

        /// <summary>A name as pages write it.</summary>
        private static string Small(string name) => char.ToLowerInvariant(name[0]) + name.Substring(1);

        // ---- From JSON to C#. ----

        private static object? Read(Json json, Type type)
        {
            if (type == typeof(Json))
            {
                return json;
            }
            if (type == typeof(object))
            {
                return json.Plain();
            }
            Type? maybe = Nullable.GetUnderlyingType(type);
            if (json.IsNull)
            {
                return maybe != null || !type.IsValueType ? null : throw json.Not($"a value ({type.Name})");
            }
            type = maybe ?? type;
            if (type.IsEnum)
            {
                string name = json.AsText();
                string? found = Enum.GetNames(type).FirstOrDefault(n => n == name || Small(n) == name);
                return found != null ? Enum.Parse(type, found) : throw json.Not($"one of {type.Name}'s names");
            }
            switch (Type.GetTypeCode(type))
            {
                case TypeCode.String:
                    return json.AsText();
                case TypeCode.Boolean:
                    return json.AsBool();
                case TypeCode.Char:
                    string text = json.AsText();
                    return text.Length == 1 ? text[0] : throw json.Not("one character");
                case TypeCode.Decimal:
                    return json.AsDecimal();
                case TypeCode.Single:
                case TypeCode.Double:
                    return Convert.ChangeType(json.AsFloat(), type, CultureInfo.InvariantCulture);
                case TypeCode.Object:
                    break;
                default:
                    return Convert.ChangeType(json.AsInt(), type, CultureInfo.InvariantCulture);
            }
            if (type.IsArray)
            {
                Type of = type.GetElementType()!;
                var array = Array.CreateInstance(of, json.Items.Count);
                for (int i = 0; i < array.Length; i++)
                {
                    array.SetValue(Read(json.Items[i], of), i);
                }
                return array;
            }
            Type[] parts = type.IsGenericType ? type.GetGenericArguments() : Type.EmptyTypes;
            if (parts.Length == 1 && Fits(typeof(List<>), out Type made))
            {
                var list = (IList)Activator.CreateInstance(made)!;
                foreach (Json one in json.Items)
                {
                    list.Add(Read(one, parts[0]));
                }
                return list;
            }
            if (parts.Length == 2 && parts[0] == typeof(string) && Fits(typeof(Dictionary<,>), out made))
            {
                var map = (IDictionary)Activator.CreateInstance(made)!;
                foreach (string name in json.Names)
                {
                    map.Add(name, Read(json[name], parts[1]));
                }
                return map;
            }
            return Make(json, type);

            // (IReadOnlyList<Item>, IEnumerable<Item>... are served by a List<Item>.)
            bool Fits(Type generic, out Type whole)
            {
                whole = generic.MakeGenericType(parts);
                return type.IsAssignableFrom(whole);
            }
        }

        private static object Make(Json json, Type type)
        {
            Shape shape = ShapeOf(type);
            object?[] arguments = shape.Given.Select(one => json.Has(Small(one.Name!))
                ? Read(json[Small(one.Name!)], one.ParameterType)
                : one.HasDefaultValue ? one.DefaultValue
                : throw json.Not($"{type.Name} with its {Small(one.Name!)}")).ToArray();
            // (A struct may have no constructor of its own.)
            object made = shape.Maker != null ? shape.Maker.Invoke(arguments) : Activator.CreateInstance(type)!;
            foreach ((string name, MemberInfo member) in shape.Members)
            {
                if (!json.Has(name) || Gives(shape.Given, name))
                {
                    continue;
                }
                if (member is PropertyInfo property)
                {
                    property.SetValue(made, Read(json[name], property.PropertyType));
                }
                else
                {
                    var field = (FieldInfo)member;
                    field.SetValue(made, Read(json[name], field.FieldType));
                }
            }
            return made;
        }

        // ---- A class of the application's as a record of the page's. ----

        private static readonly ConcurrentDictionary<Type, Shape> SHAPES = new ConcurrentDictionary<Type, Shape>();

        /// <summary>How an object is made: by the constructor without parameters, else by the one that takes the most,
        /// a record's own; and the properties and fields that make it.</summary>
        private sealed class Shape
        {
            public Shape(ConstructorInfo? maker, ParameterInfo[] given, (string, MemberInfo)[] members)
            {
                Maker = maker;
                Given = given;
                Members = members;
            }

            public ConstructorInfo? Maker { get; }
            public ParameterInfo[] Given { get; }
            public (string Name, MemberInfo Member)[] Members { get; }
        }

        private static Shape ShapeOf(Type type) => SHAPES.GetOrAdd(type, one =>
        {
            const BindingFlags PUBLIC = BindingFlags.Public | BindingFlags.Instance;
            ConstructorInfo? maker = one.GetConstructors()
                .OrderByDescending(m => m.GetParameters().Length == 0 ? int.MaxValue : m.GetParameters().Length)
                .FirstOrDefault();
            ParameterInfo[] given = maker?.GetParameters() ?? Array.Empty<ParameterInfo>();
            IEnumerable<MemberInfo> members = one.GetProperties(PUBLIC)
                .Where(p => p.GetGetMethod() != null && p.GetIndexParameters().Length == 0
                    && (p.CanWrite || Gives(given, Small(p.Name))))
                .Concat<MemberInfo>(one.GetFields(PUBLIC));
            return new Shape(maker, given, members.Select(member => (Small(member.Name), member)).ToArray());
        });

        private static bool Gives(ParameterInfo[] given, string name) => given.Any(one => Small(one.Name!) == name);
    }

    /// <summary>A value in JSON, read without reflection. A number stays as it was written: a whole one keeps its 64
    /// bits.</summary>
    public readonly struct Json
    {
        /// <summary>None for null, bool, string (a number's too), List&lt;Json&gt; or Dictionary&lt;string, Json&gt;.
        /// </summary>
        private readonly object? _held;
        private readonly bool _isNumber;

        private Json(object held, bool isNumber = false)
        {
            _held = held;
            _isNumber = isNumber;
        }

        /// <exception cref="FormatException">It is not JSON, or nests past 128 levels.</exception>
        public static Json Parse(string json) => new Parser(json).All();

        public bool IsNull => _held == null;

        public long AsInt()
        {
            string text = _isNumber ? (string)_held! : throw Not("a whole number");
            if (Whole(text, out long whole))
            {
                return whole;
            }
            // (JavaScript writes a large number as 1e21, another program 3 as 3.0.)
            double number = AsFloat();
            return Math.Abs(number) < long.MaxValue && Math.Floor(number) == number ? (long)number
                : throw Not("a whole number of 64 bits");
        }

        public double AsFloat() => _isNumber
            ? double.Parse((string)_held!, NumberStyles.Float, CultureInfo.InvariantCulture)
            : throw Not("a number");

        /// <summary>With all its digits, up to a decimal's 28.</summary>
        public decimal AsDecimal() => _isNumber
            ? decimal.Parse((string)_held!, NumberStyles.Float, CultureInfo.InvariantCulture)
            : throw Not("a number");

        public bool AsBool() => _held is bool yes ? yes : throw Not("true or false");

        public string AsText() => _held is string text && !_isNumber ? text : throw Not("a text");

        /// <summary>A list's.</summary>
        public IReadOnlyList<Json> Items => _held as List<Json> ?? throw Not("a list");

        /// <summary>The names of an object's members.</summary>
        public IReadOnlyCollection<string> Names =>
            _held is Dictionary<string, Json> members ? members.Keys : throw Not("an object");

        /// <summary>An object's member; IsNull when it has none of this name.</summary>
        public Json this[string name] =>
            _held is Dictionary<string, Json> members && members.TryGetValue(name, out Json member) ? member : default;

        /// <summary>The JSON again.</summary>
        public override string ToString() => new JsonWriter().Value(this).ToString();

        private static bool Whole(string number, out long whole) =>
            long.TryParse(number, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out whole);

        internal bool Has(string name) =>
            _held is Dictionary<string, Json> members ? members.ContainsKey(name) : throw Not("an object");

        internal FormatException Not(string wanted)
        {
            const int SHOWN = 60;
            string text = ToString();
            return new FormatException($"{wanted} was expected, not "
                + (text.Length > SHOWN ? text.Substring(0, SHOWN) + "…" : text));
        }

        /// <summary>The value of a type that C# has anyway.</summary>
        internal object? Plain() => _held switch
        {
            string text when _isNumber => Whole(text, out long whole) ? whole : (object)AsFloat(),
            List<Json> items => items.ConvertAll(item => item.Plain()),
            Dictionary<string, Json> members => members.ToDictionary(m => m.Key, m => m.Value.Plain()),
            _ => _held,
        };

        internal void Write(JsonWriter to)
        {
            switch (_held)
            {
                case null:
                    to.Null();
                    break;
                case bool yes:
                    to.Bool(yes);
                    break;
                case string text when _isNumber:
                    to.Number(text);
                    break;
                case string text:
                    to.Text(text);
                    break;
                case List<Json> items:
                    to.StartList();
                    items.ForEach(item => item.Write(to));
                    to.EndList();
                    break;
                case Dictionary<string, Json> members:
                    to.StartObject();
                    foreach (KeyValuePair<string, Json> member in members)
                    {
                        to.Name(member.Key);
                        member.Value.Write(to);
                    }
                    to.EndObject();
                    break;
            }
        }

        private struct Parser
        {
            private const int DEPTH = 128;

            private readonly string _text;
            private int _at;

            public Parser(string text)
            {
                _text = text;
                _at = 0;
            }

            public Json All()
            {
                Json value = Value(DEPTH);
                Space();
                return _at == _text.Length ? value : throw Wrong();
            }

            private Json Value(int depth)
            {
                Space();
                switch (Next)
                {
                    case '[' when depth > 0:
                        _at++;
                        var items = new List<Json>();
                        for (bool more = !Ends(']'); more; more = More(']'))
                        {
                            items.Add(Value(depth - 1));
                        }
                        return new Json(items);
                    case '{' when depth > 0:
                        _at++;
                        var members = new Dictionary<string, Json>();
                        for (bool more = !Ends('}'); more; more = More('}'))
                        {
                            string name = Text();
                            Space();
                            Take(':');
                            members[name] = Value(depth - 1);
                        }
                        return new Json(members);
                    case '"':
                        return new Json(Text());
                    case 't':
                        return Word("true", new Json(true));
                    case 'f':
                        return Word("false", new Json(false));
                    case 'n':
                        return Word("null", default);
                    default:
                        return Number();
                }
            }

            private char Next => _at < _text.Length ? _text[_at] : '\0';

            private void Space()
            {
                while (Next == ' ' || Next == '\t' || Next == '\n' || Next == '\r')
                {
                    _at++;
                }
            }

            private bool Eat(char c)
            {
                bool there = Next == c;
                _at += there ? 1 : 0;
                return there;
            }

            private void Take(char c)
            {
                if (!Eat(c))
                {
                    throw Wrong();
                }
            }

            private bool Ends(char close)
            {
                Space();
                return Eat(close);
            }

            private bool More(char close)
            {
                if (Ends(close))
                {
                    return false;
                }
                Take(',');
                Space();
                return true;
            }

            private Json Word(string word, Json value)
            {
                if (string.CompareOrdinal(_text, _at, word, 0, word.Length) != 0)
                {
                    throw Wrong();
                }
                _at += word.Length;
                return value;
            }

            private Json Number()
            {
                int from = _at;
                Eat('-');
                if (!Eat('0'))
                {
                    Digits();
                }
                if (Eat('.'))
                {
                    Digits();
                }
                if (Eat('e') || Eat('E'))
                {
                    if (!Eat('+'))
                    {
                        Eat('-');
                    }
                    Digits();
                }
                return new Json(_text.Substring(from, _at - from), true);
            }

            private void Digits()
            {
                int from = _at;
                while (Next >= '0' && Next <= '9')
                {
                    _at++;
                }
                if (_at == from)
                {
                    throw Wrong();
                }
            }

            private string Text()
            {
                Take('"');
                int from = _at;
                StringBuilder? changed = null;
                while (!Eat('"'))
                {
                    if (Next < ' ')
                    {
                        throw Wrong();
                    }
                    if (Next != '\\')
                    {
                        _at++;
                        continue;
                    }
                    changed = (changed ?? new StringBuilder()).Append(_text, from, _at - from);
                    _at++;
                    changed.Append(Escaped());
                    from = _at;
                }
                int length = _at - 1 - from;
                return changed == null ? _text.Substring(from, length) : changed.Append(_text, from, length).ToString();
            }

            private char Escaped()
            {
                char c = Next;
                _at++;
                switch (c)
                {
                    case '"':
                    case '\\':
                    case '/':
                        return c;
                    case 'b':
                        return '\b';
                    case 'f':
                        return '\f';
                    case 'n':
                        return '\n';
                    case 'r':
                        return '\r';
                    case 't':
                        return '\t';
                    case 'u' when _at + 4 <= _text.Length && ushort.TryParse(_text.Substring(_at, 4),
                        NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out ushort code):
                        _at += 4;
                        return (char)code;
                    default:
                        throw Wrong();
                }
            }

            private FormatException Wrong() => new FormatException($"not JSON, or too deep, at character {_at + 1}");
        }
    }

    /// <summary>Writes JSON without reflection: new JsonWriter().StartList().Int(1).EndList().ToString()</summary>
    public sealed class JsonWriter
    {
        private readonly StringBuilder _text = new StringBuilder();
        /// <summary>What comes next in the list or the object has something before it.</summary>
        private bool _follows;

        public JsonWriter StartList() => Open('[');

        public JsonWriter EndList() => Close(']');

        public JsonWriter StartObject() => Open('{');

        public JsonWriter EndObject() => Close('}');

        /// <summary>A member's name; its value comes next.</summary>
        public JsonWriter Name(string name)
        {
            Text(name)._text.Append(':');
            _follows = false;
            return this;
        }

        public JsonWriter Int(long value) => Number(value.ToString(CultureInfo.InvariantCulture));

        /// <exception cref="ArgumentException">It is infinite or not a number: JSON has none.</exception>
        public JsonWriter Float(double value) => double.IsNaN(value) || double.IsInfinity(value)
            ? throw new ArgumentException($"{value} has no JSON", nameof(value))
            : Number(value.ToString("R", CultureInfo.InvariantCulture));

        /// <summary>With all its digits; 5.0 is 5, as a double's is.</summary>
        public JsonWriter Decimal(decimal value) =>
            Number(value.ToString("0.############################", CultureInfo.InvariantCulture));

        public JsonWriter Bool(bool value) => Number(value ? "true" : "false");

        public JsonWriter Null() => Number("null");

        public JsonWriter Text(string value)
        {
            Before().Append('"');
            foreach (char c in value)
            {
                if (c == '"' || c == '\\')
                {
                    _text.Append('\\').Append(c);
                }
                else if (c < ' ')
                {
                    _text.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                }
                else
                {
                    _text.Append(c);
                }
            }
            _text.Append('"');
            return this;
        }

        public JsonWriter Value(Json value)
        {
            value.Write(this);
            return this;
        }

        public override string ToString() => _text.ToString();

        /// <summary>A number or a word, as JSON writes it.</summary>
        internal JsonWriter Number(string text)
        {
            Before().Append(text);
            return this;
        }

        private StringBuilder Before()
        {
            if (_follows)
            {
                _text.Append(',');
            }
            _follows = true;
            return _text;
        }

        private JsonWriter Open(char bracket)
        {
            Before().Append(bracket);
            _follows = false;
            return this;
        }

        private JsonWriter Close(char bracket)
        {
            _text.Append(bracket);
            _follows = true;
            return this;
        }
    }
}
