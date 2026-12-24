// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using UnityEngine;

namespace NUnit.Framework
{
    public sealed class SetUpAttribute : Attribute
    {
    }

    public sealed class TearDownAttribute : Attribute
    {
    }

    public sealed class ValuesAttribute : Attribute
    {
        internal readonly object[] Given;

        public ValuesAttribute(params object[] args) => Given = args;
    }

    public class AssertionException : Exception
    {
        public AssertionException(string message)
            : base(message)
        {
        }
    }

    public class IgnoreException : Exception
    {
        public IgnoreException(string message)
            : base(message)
        {
        }
    }

    public delegate void TestDelegate();

    public static class Assert
    {
        public static void Ignore(string message) => throw new IgnoreException(message);

        public static void AreEqual(object expected, object actual) =>
            IsTrue(Equals(expected, actual), $"{actual} is not {expected}");

        public static void AreSame(object expected, object actual) => IsTrue(ReferenceEquals(expected, actual), "not the same");

        public static void Less(float arg1, float arg2, string message, params object[] args) => IsTrue(arg1 < arg2, message);

        public static void IsTrue(bool condition, string message, params object[] args)
        {
            if (!condition)
            {
                throw new AssertionException(message);
            }
        }

        public static T Throws<T>(TestDelegate code)
            where T : Exception
        {
            try
            {
                code();
            }
            catch (T e)
            {
                return e;
            }
            throw new AssertionException($"{typeof(T).Name} was not thrown");
        }
    }
}

namespace UnityEngine.TestTools
{
    using NUnit.Framework;

    public sealed class UnityTestAttribute : Attribute
    {
    }

    public static class LogAssert
    {
        private static readonly Queue<(LogType Type, Regex Message)> EXPECTED = new Queue<(LogType, Regex)>();
        private static int _judged;

        public static void Expect(LogType type, Regex message) => EXPECTED.Enqueue((type, message));

        /// <summary>Each error in the Console is the next one that the test expects, or it fails the test.</summary>
        internal static void Judge()
        {
            foreach ((LogType type, string text) in Debug.Lines.Skip(_judged))
            {
                _judged++;
                if (EXPECTED.Count > 0 && EXPECTED.Peek().Type == type && EXPECTED.Peek().Message.IsMatch(text))
                {
                    EXPECTED.Dequeue();
                }
                else if (type != LogType.Log && type != LogType.Warning)
                {
                    throw new AssertionException($"not expected in the Console: {text}");
                }
            }
        }

        /// <summary>What a test expected, and did not come, fails it.</summary>
        internal static void End()
        {
            try
            {
                Judge();
                string missing = string.Join(", ", EXPECTED.Select(one => one.Message));
                Assert.IsTrue(missing == "", $"expected in the Console, and not there: {missing}");
            }
            finally
            {
                EXPECTED.Clear();
                Debug.Clear();
                _judged = 0;
            }
        }
    }
}
