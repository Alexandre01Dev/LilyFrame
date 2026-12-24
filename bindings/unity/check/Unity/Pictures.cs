// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Runtime.InteropServices;
using System.Text;
using Unity.Collections;

namespace Unity.Collections
{
    public struct NativeArray<T>
        where T : struct
    {
        internal IntPtr Memory;
    }
}

namespace Unity.Collections.LowLevel.Unsafe
{
    public static class NativeArrayUnsafeUtility
    {
        public static unsafe void* GetUnsafePtr<T>(this NativeArray<T> nativeArray)
            where T : struct => (void*)nativeArray.Memory;
    }
}

namespace UnityEngine
{
    public enum TextureFormat { BGRA32 = 14 }

    public enum TextureWrapMode { Clamp = 1 }

    public class Texture : Object
    {
        public int width { get; internal set; }

        public int height { get; internal set; }

        public TextureWrapMode wrapMode { get; set; }
    }

    /// <summary>In memory, BGRA32 whatever it is asked. The first row is what Unity shows at the bottom.</summary>
    public sealed class Texture2D : Texture
    {
        internal readonly bool Linear;

        /// <summary>What the graphics card was given last.</summary>
        internal byte[] Shown;
        internal int Applied;
        private IntPtr _memory;

        public Texture2D(int width, int height, TextureFormat textureFormat, bool mipChain, bool linear)
        {
            Linear = linear;
            Reinitialize(width, height);
        }

        private int Size => width * height * 4;

        public bool Reinitialize(int width, int height)
        {
            Marshal.FreeHGlobal(_memory);
            this.width = width;
            this.height = height;
            _memory = Marshal.AllocHGlobal(Size);
            return true;
        }

        public NativeArray<T> GetRawTextureData<T>()
            where T : struct => new NativeArray<T> { Memory = _memory };

        public Color GetPixel(int x, int y)
        {
            int bgra = Marshal.ReadInt32(_memory, (y * width + x) * 4);
            return new Color32((byte)(bgra >> 16), (byte)(bgra >> 8), (byte)bgra, (byte)(bgra >> 24));
        }

        public void SetPixel(int x, int y, Color color)
        {
            Color32 c = color;
            Marshal.WriteInt32(_memory, (y * width + x) * 4, c.a << 24 | c.r << 16 | c.g << 8 | c.b);
        }

        public void Apply(bool updateMipmaps, bool makeNoLongerReadable)
        {
            Applied++;
            Shown = new byte[Size];
            Marshal.Copy(_memory, Shown, 0, Size);
        }

        internal override void End() => Marshal.FreeHGlobal(_memory);
    }

    public static class ImageConversion
    {
        public static byte[] EncodeToPNG(this Texture2D tex)
        {
            // An image's first row is its top, and a texture's its bottom.
            var rows = new MemoryStream();
            for (int y = tex.height - 1; y >= 0; y--)
            {
                rows.WriteByte(0);
                for (int x = 0; x < tex.width; x++)
                {
                    Color32 c = tex.GetPixel(x, y);
                    rows.Write(new[] { c.r, c.g, c.b, c.a }, 0, 4);
                }
            }
            byte[] raw = rows.ToArray();
            var body = new MemoryStream();
            body.Write(new byte[] { 0x78, 0x01 }, 0, 2);
            using (var packed = new DeflateStream(body, CompressionLevel.Fastest, true))
            {
                packed.Write(raw, 0, raw.Length);
            }
            uint low = 1;
            uint high = 0;
            foreach (byte one in raw)
            {
                low = (low + one) % 65521;
                high = (high + low) % 65521;
            }
            Write(body, high << 16 | low);

            var header = new MemoryStream();
            Write(header, (uint)tex.width);
            Write(header, (uint)tex.height);
            header.Write(new byte[] { 8, 6, 0, 0, 0 }, 0, 5);

            var png = new MemoryStream();
            png.Write(new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 }, 0, 8);
            Chunk(png, "IHDR", header.ToArray());
            Chunk(png, "IDAT", body.ToArray());
            Chunk(png, "IEND", new byte[0]);
            return png.ToArray();
        }

        private static void Chunk(Stream png, string kind, byte[] body)
        {
            Write(png, (uint)body.Length);
            uint check = ~0u;
            foreach (byte[] part in new[] { Encoding.ASCII.GetBytes(kind), body })
            {
                png.Write(part, 0, part.Length);
                foreach (byte one in part)
                {
                    check ^= one;
                    for (int bit = 0; bit < 8; bit++)
                    {
                        check = (check & 1) != 0 ? check >> 1 ^ 0xedb88320 : check >> 1;
                    }
                }
            }
            Write(png, ~check);
        }

        private static void Write(Stream to, uint value)
        {
            for (int shift = 24; shift >= 0; shift -= 8)
            {
                to.WriteByte((byte)(value >> shift));
            }
        }
    }

    public sealed class Shader : Object
    {
    }

    public sealed class Material : Object
    {
        internal readonly Shader Shader;

        public Material(Shader shader) => Shader = shader ?? throw new ArgumentNullException(nameof(shader));

        public Texture mainTexture { get; set; }

        public Vector2 mainTextureScale { get; set; }

        public Vector2 mainTextureOffset { get; set; }
    }

    public static class Resources
    {
        private static readonly Dictionary<string, Shader> LOADED = new Dictionary<string, Shader>();

        /// <summary>The package's: Unity has one for all.</summary>
        internal static string Folder { get; set; }

        /// <summary>A shader, which is not compiled. Null when there is no such file.</summary>
        public static T Load<T>(string path)
            where T : Object
        {
            if (!LOADED.TryGetValue(path, out Shader shader) && File.Exists(Path.Combine(Folder, path + ".shader")))
            {
                LOADED[path] = shader = new Shader { name = path };
            }
            return shader as T;
        }
    }

    public enum RenderMode { ScreenSpaceOverlay, ScreenSpaceCamera, WorldSpace }

    public sealed class Canvas : Behaviour
    {
        public RenderMode renderMode { get; set; }

        public float scaleFactor { get; set; } = 1;

        public Camera worldCamera { get; set; }
    }

    /// <summary>In front of the screen, which is the world: a ray goes straight through a pixel.</summary>
    public sealed class Camera : Behaviour
    {
        public Ray ScreenPointToRay(Vector3 pos) => new Ray(pos, new Vector3(0, 0, 1));
    }

    public static class RectTransformUtility
    {
        public static bool ScreenPointToLocalPointInRectangle(
            RectTransform rect, Vector2 screenPoint, Camera cam, out Vector2 localPoint)
        {
            localPoint = rect.Local(screenPoint);
            return true;
        }

        public static Vector2 WorldToScreenPoint(Camera cam, Vector3 worldPoint) => worldPoint;
    }

    public interface ICanvasRaycastFilter
    {
        bool IsRaycastLocationValid(Vector2 sp, Camera eventCamera);
    }

    public sealed class MeshRenderer : Component
    {
        public bool enabled { get; set; } = true;

        public Material sharedMaterial { get; set; }
    }

    public struct RaycastHit
    {
        public Vector2 textureCoord { get; internal set; }
    }

    /// <summary>A quad of <see cref="WIDTH"/> by <see cref="HEIGHT"/> pixels in the middle of the screen.</summary>
    public sealed class MeshCollider : Component
    {
        internal const float WIDTH = 300;
        internal const float HEIGHT = 200;

        public bool Raycast(Ray ray, out RaycastHit hitInfo, float maxDistance)
        {
            float u = (ray.origin.x - (Screen.width - WIDTH) / 2) / WIDTH;
            float v = (ray.origin.y - (Screen.height - HEIGHT) / 2) / HEIGHT;
            hitInfo = new RaycastHit { textureCoord = new Vector2(u, v) };
            return u >= 0 && u <= 1 && v >= 0 && v <= 1;
        }
    }
}
