using System.Buffers.Binary;
using System.IO.Compression;
using LilyFrame.Embed;

/// <summary>Writes the picture of a view in a PNG file: .NET alone has nothing that does.</summary>
static class Png
{
    public static void Save(string file, View view)
    {
        byte[] bgra = [];
        Frame picture = default;
        view.CopyPixels(ref bgra, ref picture);
        var data = new MemoryStream();
        using (var rows = new ZLibStream(data, CompressionLevel.Optimal))
        {
            for (int at = 0; at < bgra.Length; at += 4)
            {
                if (at % picture.Stride == 0)
                {
                    rows.WriteByte(0); // The row's filter: none.
                }
                // A page's colours are multiplied by their opacity, a PNG's are not.
                int alpha = Math.Max(1, (int)bgra[at + 3]);
                rows.WriteByte((byte)(bgra[at + 2] * 255 / alpha));
                rows.WriteByte((byte)(bgra[at + 1] * 255 / alpha));
                rows.WriteByte((byte)(bgra[at] * 255 / alpha));
                rows.WriteByte(bgra[at + 3]);
            }
        }
        using FileStream png = File.Create(file);
        png.Write([0x89, .. "PNG\r\n\x1a\n"u8]);
        Part(png, [.. "IHDR"u8, .. Number(picture.Width), .. Number(picture.Height), 8, 6, 0, 0, 0]);
        Part(png, [.. "IDAT"u8, .. data.ToArray()]);
        Part(png, [.. "IEND"u8]);
        Console.WriteLine($"{png.Name}: {picture.Width} by {picture.Height} pixels");
    }

    private static void Part(Stream png, byte[] named)
    {
        uint check = uint.MaxValue;
        foreach (byte b in named)
        {
            check ^= b;
            for (int bit = 0; bit < 8; bit++)
            {
                check = (check >> 1) ^ ((check & 1) * 0xEDB88320);
            }
        }
        png.Write(Number(named.Length - 4));
        png.Write(named);
        png.Write(Number((int)~check));
    }

    private static byte[] Number(int value)
    {
        var bytes = new byte[4];
        BinaryPrimitives.WriteInt32BigEndian(bytes, value);
        return bytes;
    }
}
