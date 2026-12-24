// Runs the package on stand-ins for Unity, with the real native library: its own tests, then those beside this file.
//   Run <folder> <folder for the pictures>     from the project's folder, where Unity's editor runs
// The first holds project/ and player/, as check.sh makes them. Exit code 0 when every test passes.
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading;
using LilyFrame;
using LilyFrame.Tests;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.TestTools;
using Object = UnityEngine.Object;

internal static class Program
{
    private static readonly Type[] TESTS =
    {
        typeof(PageTests), typeof(ComponentTests), typeof(InputTests), typeof(SampleTests),
    };

    private static readonly Loop LOOP = new Loop();
    private static readonly List<(string Why, string Test)> LEFT_OUT = new List<(string, string)>();
    private static int _passed;
    private static int _failed;

    private static int Main(string[] given)
    {
        SynchronizationContext.SetSynchronizationContext(LOOP);
#if UNITY_EDITOR
        Application.isEditor = true;
        Application.dataPath = Path.Combine(given[0], "project", "Assets");
#else
        Application.dataPath = Path.Combine(given[0], "player");
#endif
        Application.streamingAssetsPath = Path.Combine(Application.dataPath, "StreamingAssets");
        Application.persistentDataPath = Path.Combine(given[0], "data");
        Application.temporaryCachePath = given[1];
        Resources.Folder = Path.GetFullPath("Packages/com.lilyframe.embed/Runtime/Resources");
        // (Asked before the first page, which is when a game needs to know.)
        Console.WriteLine($"  pages of the web: {(LilyFramePage.Machine.Web ? "yes" : "none here")}");

        foreach (Type type in TESTS)
        {
            foreach (MethodInfo test in type.GetMethods().Where(one => one.IsDefined(typeof(UnityTestAttribute))))
            {
                Test(type, test);
            }
        }
        foreach (IGrouping<string, string> left in LEFT_OUT.GroupBy(one => one.Why, one => one.Test))
        {
            Console.WriteLine($"  {left.Key}: {string.Join(", ", left.Distinct())}");
        }
        Console.WriteLine($"  {_passed} tests passed, {_failed} failed");
        return _failed == 0 ? 0 : 1;
    }

    /// <summary>One test, with each of the values its parameter has.</summary>
    private static void Test(Type type, MethodInfo test)
    {
#if !UNITY_EDITOR
        if (test.Name.StartsWith("AFroglet"))
        {
            LEFT_OUT.Add(("for the editor alone, which has a compiler", test.Name));
            return;
        }
#endif
        ParameterInfo parameter = test.GetParameters().SingleOrDefault();
        foreach (object value in parameter?.GetCustomAttribute<ValuesAttribute>().Given ?? new object[] { null })
        {
            object[] values = parameter == null ? null : new[] { value };
            object tests = Activator.CreateInstance(type);
            string failure = null;
            bool leftOut = false;
            try
            {
                Tell<SetUpAttribute>(tests);
                Run((IEnumerator)test.Invoke(tests, values));
            }
            catch (IgnoreException e)
            {
                leftOut = true;
                LEFT_OUT.Add((e.Message, test.Name));
            }
            catch (AssertionException e)
            {
                failure = e.Message;
            }
            catch (Exception e)
            {
                failure = e.ToString();
            }
            Tell<TearDownAttribute>(tests);
            Object.Bury();
            try
            {
                LogAssert.End();
                string kept = string.Join(", ", Object.Living.Where(one => one is Component || one is Texture || one is Material));
                Assert.IsTrue(kept == "", $"not destroyed: {kept}");
            }
            catch (AssertionException e)
            {
                failure ??= e.Message;
            }
            if (failure != null)
            {
                _failed++;
                Console.WriteLine($"  failed: {test.Name}({value}): {failure}");
            }
            else if (!leftOut)
            {
                _passed++;
            }
        }
    }

    private static void Run(IEnumerator steps)
    {
        while (steps.MoveNext())
        {
            if (steps.Current is IEnumerator inner)
            {
                Run(inner);
            }
            else
            {
                LOOP.Frame();
                LogAssert.Judge();
            }
        }
    }

    private static void Tell<T>(object tests)
        where T : Attribute
    {
        foreach (MethodInfo method in tests.GetType().GetMethods().Where(one => one.IsDefined(typeof(T))))
        {
            method.Invoke(tests, null);
        }
    }
}
