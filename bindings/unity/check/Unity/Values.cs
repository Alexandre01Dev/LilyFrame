// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;

namespace UnityEngine
{
    public struct Vector2
    {
        public float x, y;

        public Vector2(float x, float y)
        {
            this.x = x;
            this.y = y;
        }

        public static Vector2 zero => default;

        public static Vector2 operator -(Vector2 a) => new Vector2(-a.x, -a.y);

        public static Vector2 operator /(Vector2 a, float d) => new Vector2(a.x / d, a.y / d);

        public static implicit operator Vector2(Vector3 v) => new Vector2(v.x, v.y);

        public static implicit operator Vector3(Vector2 v) => new Vector3(v.x, v.y);
    }

    public struct Vector3
    {
        public float x, y, z;

        public Vector3(float x, float y, float z)
        {
            this.x = x;
            this.y = y;
            this.z = z;
        }

        public Vector3(float x, float y)
            : this(x, y, 0)
        {
        }
    }

    public struct Rect
    {
        public Rect(float x, float y, float width, float height)
        {
            xMin = x;
            yMin = y;
            this.width = width;
            this.height = height;
        }

        public float xMin { get; }

        public float yMin { get; }

        public float yMax => yMin + height;

        public float width { get; }

        public float height { get; }
    }

    public struct Ray
    {
        public Ray(Vector3 origin, Vector3 direction)
        {
            this.origin = origin;
            this.direction = direction;
        }

        public Vector3 origin { get; }

        public Vector3 direction { get; }
    }

    public struct Color
    {
        public float r, g, b, a;

        public Color(float r, float g, float b, float a)
        {
            this.r = r;
            this.g = g;
            this.b = b;
            this.a = a;
        }

        public static Color clear => default;
    }

    public struct Color32
    {
        public byte r, g, b, a;

        public Color32(byte r, byte g, byte b, byte a)
        {
            this.r = r;
            this.g = g;
            this.b = b;
            this.a = a;
        }

        public static implicit operator Color(Color32 c) => new Color(c.r / 255f, c.g / 255f, c.b / 255f, c.a / 255f);

        public static implicit operator Color32(Color c) => new Color32(Byte(c.r), Byte(c.g), Byte(c.b), Byte(c.a));

        private static byte Byte(float part) => (byte)Math.Round(part * 255);
    }

    public static class Mathf
    {
        public const float Infinity = float.PositiveInfinity;

        public static int Max(int a, int b) => Math.Max(a, b);

        public static int RoundToInt(float f) => (int)Math.Round(f);

        public static float Clamp(float value, float min, float max) => Math.Max(min, Math.Min(max, value));
    }

    public static class Random
    {
        public static int Range(int minInclusive, int maxExclusive) => minInclusive;
    }
}
