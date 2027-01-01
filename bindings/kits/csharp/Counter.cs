// A page with a button that calls this program. No window here: the program presses the button itself, then keeps the picture.
using LilyFrame.Embed;

int count = 0;
using Page page = Page.Open("counter.html", new ViewOptions { Width = 320, Height = 220, Scale = 2 });
page.Define("add", () => // what <button data-call="add"> calls
{
    page.Set("count", ++count);
    Console.WriteLine($"the page called add: {count}");
});
page.WaitIdle(10_000); // (with a window: page.Update at each of its frames)
for (int i = 0; i < 3; i++)
{
    page.PointerDown(160, 150);
    page.PointerUp(160, 150);
    page.WaitIdle(10_000);
}
Png.Save("counter.png", page);
