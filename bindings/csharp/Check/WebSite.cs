using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Text;

/// <summary>A site on this machine, whose page is the same whatever is asked of it. Without another, it is named Shop, red,
/// a click turns it green and moves it to /paid without loading it, and its script asks for /given where the application
/// gives it something. (The check of Avalonia's control has it too.)</summary>
sealed class WebSite : IDisposable
{
    public const int RED = 0xc80000, GREEN = 0x00c800;

    private const string PAGE = """
        <!doctype html><title>Shop</title>
        <body style="margin: 0; background: rgb(200, 0, 0)">
        <script>
          if (window.lilyframe) fetch("/given");
          addEventListener("click", () => {
            document.body.style.background = "rgb(0, 200, 0)";
            history.pushState(null, "", "/paid");
          });
        </script>
        """;

    /// <summary>One that uses what the application gives it: a button that buys two swords, a function `twice`, an echo of
    /// each message, all that it was told in `heard`, and a link under the button.</summary>
    public const string BOUND = """
        <!doctype html><title>Bound</title>
        <style>body { margin: 0 } button, a { position: absolute; width: 100px; height: 80px } a { top: 100px }</style>
        <button>Buy</button><a>Elsewhere</a>
        <script>
          const program = globalThis.lilyframe;
          const heard = [];
          program?.watch("gold", (gold) => heard.push(gold));
          program?.provide({ twice: (n) => n * 2 });
          if (program) program.onmessage = (message) => { heard.push(message); program.postMessage({ echo: message }); };
          document.querySelector("button").onclick = async () =>
            program?.postMessage(await program.app.buy("Sword", 2));
        </script>
        """;

    private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    private readonly byte[] _page;

    public WebSite(string page = PAGE)
    {
        _page = Encoding.UTF8.GetBytes(page);
        _listener.Start();
        new Thread(Serve) { IsBackground = true }.Start();
    }

    /// <summary>The paths it was asked for.</summary>
    public ConcurrentQueue<string> Asked { get; } = new();

    public string Origin => $"http://{_listener.LocalEndpoint}";

    public string At(string path) => Origin + path;

    public void Dispose() => _listener.Stop();

    private void Serve()
    {
        try
        {
            while (true)
            {
                TcpClient client = _listener.AcceptTcpClient();
                Task.Run(() => Answer(client));
            }
        }
        catch (Exception e) when (e is SocketException or ObjectDisposedException or InvalidOperationException)
        {
            // It is stopped.
        }
    }

    private void Answer(TcpClient client)
    {
        using (client)
        {
            using var lines = new StreamReader(client.GetStream());
            if (lines.ReadLine()?.Split(' ') is not [_, var path, ..])
            {
                return;
            }
            while (lines.ReadLine() is { Length: > 0 })
            {
            }
            Asked.Enqueue(path);
            client.GetStream().Write([.. Encoding.UTF8.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n"
                + $"Content-Length: {_page.Length}\r\nConnection: close\r\n\r\n"), .. _page]);
        }
    }
}
