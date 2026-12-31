// Starts the visit: FrogLight, in the folder "app" beside this program, on the page beside it, which it lets run its own native code. (Windows has no Info.plist to say so.)
// It writes nothing, unpacks nothing, and asks for no right.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Windows.Forms;

[assembly: AssemblyTitle("Welcome to LilyFrame")]
[assembly: AssemblyCompany("Alexandre Taillet")]
[assembly: AssemblyProduct("Welcome to LilyFrame")]
[assembly: AssemblyCopyright("Copyright (c) 2026 Alexandre Taillet and contributing authors")]

static class Launcher {
    static int Say(string what) { MessageBox.Show(what, "Welcome to LilyFrame", MessageBoxButtons.OK, MessageBoxIcon.Warning); return 1; }

    [STAThread]
    static int Main(string[] args) {
        try {
            string folder = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "app"), program = Path.Combine(folder, "FrogLightApp.exe");
            if (!File.Exists(program)) return Say("The folder \"app\" is not beside this program.\n\nIf you opened it from the .zip, extract the whole folder first, then start it again.");
            var start = new ProcessStartInfo(program, "--app --grant froglet-native" + string.Concat(args.Select(a => " \"" + a + "\""))) { UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = folder, RedirectStandardError = true };
            // What this PC may have set for a development FrogLight stays out of it.
            foreach (string n in start.EnvironmentVariables.Keys.Cast<string>().Where(n => new[] { "FROG", "LILY", "LFH_", "LFJS_", "GRAPHIC_ANGLE" }.Any(n.ToUpperInvariant().StartsWith)).ToList()) start.EnvironmentVariables.Remove(n);
            // No picture of the last visit before the film, and no report of the engine's on the disk when a picture is late.
            start.EnvironmentVariables["FROGLIGHT_STARTUP_SNAPSHOT"] = "0"; start.EnvironmentVariables["FROG_TRACE"] = "0";
            string said = "";
            using (var p = Process.Start(start)) {
                p.ErrorDataReceived += (s, e) => { if (e.Data != null) { said += e.Data + "\n"; if (said.Length > 8000) said = said.Substring(said.Length - 8000); } };
                p.BeginErrorReadLine(); p.WaitForExit();
                return p.ExitCode == 0 ? 0 : Say("The visit stopped (code " + p.ExitCode + ").\n\n" + said);
            }
        } catch (Exception e) { return Say("The visit could not start.\n\n" + e.Message); }
    }
}
