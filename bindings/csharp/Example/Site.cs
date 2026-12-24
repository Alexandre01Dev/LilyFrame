// A page of the web, opened as a page of the application's own is, and whose page it is.
using LilyFrame.Embed;

static class Site
{
    public static bool Run(string address)
    {
        try
        {
            using Page page = Page.Open(address, new ViewOptions { Width = 900, Height = 600, Scale = 2 });
            page.WaitIdle(10_000);
            string title = "";
            page.Poll(said => title = said.Kind is EventKind.Loaded or EventKind.Title ? said.Text : title);
            // Where the page shown really is, whatever it says of itself.
            Console.WriteLine($"{page.Address}: {title}");
            Png.Save("site.png", page);
            return true;
        }
        catch (EmbedException why)
        {
            // (Where no page of the web is shown, it says what is missing.)
            Console.Error.WriteLine(why.Message);
            return false;
        }
    }
}
