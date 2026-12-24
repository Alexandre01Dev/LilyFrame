// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;

namespace UnityEngine
{
    public enum RuntimePlatform { OSXEditor = 0, OSXPlayer = 1, LinuxPlayer = 13 }

    public static class Application
    {
        /// <summary>One of the players', also in the editor: the package asks only whether it is macOS.</summary>
        public static RuntimePlatform platform { get; } =
            RuntimeInformation.IsOSPlatform(OSPlatform.OSX) ? RuntimePlatform.OSXPlayer : RuntimePlatform.LinuxPlayer;

        public static bool isEditor { get; internal set; }

        public static string dataPath { get; internal set; }

        public static string streamingAssetsPath { get; internal set; }

        public static string persistentDataPath { get; internal set; }

        public static string temporaryCachePath { get; internal set; }

        /// <summary>Quit was called.</summary>
        internal static bool Left { get; private set; }

        public static void Quit() => Left = true;

        public static void Quit(int exitCode) => Left = true;
    }

    public enum LogType { Error, Assert, Warning, Log, Exception }

    public static class Debug
    {
        /// <summary>What the Console holds.</summary>
        internal static ConcurrentQueue<(LogType Type, string Text)> Lines { get; private set; }
            = new ConcurrentQueue<(LogType, string)>();

        internal static IEnumerable<string> Errors =>
            Lines.Where(line => line.Type == LogType.Error || line.Type == LogType.Exception).Select(line => line.Text);

        public static void Log(object message) => Log(message, null);

        public static void Log(object message, Object context) => Lines.Enqueue((LogType.Log, message.ToString()));

        public static void LogWarning(object message, Object context) =>
            Lines.Enqueue((LogType.Warning, message.ToString()));

        public static void LogError(object message) => LogError(message, null);

        public static void LogError(object message, Object context) =>
            Lines.Enqueue((LogType.Error, message.ToString()));

        public static void LogException(Exception exception, Object context) =>
            Lines.Enqueue((LogType.Exception, exception.ToString()));

        internal static void Clear() => Lines = new ConcurrentQueue<(LogType, string)>();

        /// <summary>Runs what Unity calls: what it throws is told in the Console, and Unity goes on.</summary>
        internal static void Try(Action action)
        {
            try
            {
                action();
            }
            catch (Exception e)
            {
                LogException(e, null);
            }
        }
    }

    public static class Time
    {
        private static readonly Stopwatch SINCE_THE_START = Stopwatch.StartNew();

        public static float realtimeSinceStartup => (float)SINCE_THE_START.Elapsed.TotalSeconds;
    }

    public static class Screen
    {
        public static int width => 1920;

        public static int height => 1200;
    }

    public static class PlayerPrefs
    {
        private static readonly Dictionary<string, string> KEPT = new Dictionary<string, string>();

        public static string GetString(string key, string defaultValue) =>
            KEPT.TryGetValue(key, out string value) ? value : defaultValue;

        public static void SetString(string key, string value) => KEPT[key] = value;
    }

    public static class AudioListener
    {
        public static float volume { get; set; } = 1;
    }
}
