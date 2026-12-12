using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop.Tests;

// RTLD_NOLOAD observes process-wide state. Isolate load/unload checks from other test collections.
[CollectionDefinition(NativeLifetimeCollection.NAME, DisableParallelization = true)]
public sealed class NativeLifetimeCollection
{
    public const string NAME = "Native library lifetime";
}

[Collection(NativeLifetimeCollection.NAME)]
public sealed class NativeLifetimeTests
{
    private const int RTLD_LAZY = 1;
    private const int RTLD_NOLOAD_DARWIN = 0x10;
    private const int RTLD_NOLOAD_LINUX = 0x4;

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate IntPtr DlOpen([MarshalAs(UnmanagedType.LPUTF8Str)] string path, int flags);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DlClose(IntPtr handle);

    [Fact]
    public void MissingLayoutExportNamesTheMissingSymbolAndReleasesTheModule()
    {
        string path = FixturePath("lf_ui_missing_batch");
        CheckUnloadObservation(path);
        for (int attempt = 0; attempt < 3; attempt++)
        {
            EntryPointNotFoundException error =
                Assert.Throws<EntryPointNotFoundException>(() => new RustUiLayout(path));
            Assert.Contains("lf_ui_layout_batch", error.Message, StringComparison.Ordinal);
            Assert.Contains(path, error.Message, StringComparison.Ordinal);
            Assert.False(IsLoaded(path)); // No GC: a failing constructor releases the module synchronously.
        }
    }

    [Fact]
    public void IncompatibleAbiNamesBothVersionsAndReleasesTheModuleBeforeProbingLayout()
    {
        string path = FixturePath("lf_ui_wrong_abi");
        CheckUnloadObservation(path);
        for (int attempt = 0; attempt < 3; attempt++)
        {
            NotSupportedException error = Assert.Throws<NotSupportedException>(() => new RustUiLayout(path));
            Assert.Contains("ABI 1", error.Message, StringComparison.Ordinal);
            Assert.Contains("reported 99", error.Message, StringComparison.Ordinal);
            Assert.Contains(path, error.Message, StringComparison.Ordinal);
            Assert.False(IsLoaded(path));
        }
    }

    [Fact]
    public void LiveBindingStillRunsRealLayoutAfterForcedCollections()
    {
        using RustUiLayout layout = NativeLayoutTests.Open();
        UiNode[] nodes = [new(UiNode.ROOT, UiDirection.Row, 20, 10, rgba: 0x12345678)];
        UiRect[] output = new UiRect[nodes.Length];
        for (int i = 0; i < 3; i++)
        {
            if (i > 0)
            {
                CollectAndDrainFinalizers();
            }
            Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, output, out uint count));
            Assert.Equal(1u, count);
            Assert.Equal(new UiRect(0, 0, 20, 10, 0x12345678, 0), output[0]);
        }
    }

    [Fact]
    public void DisposeReleasesTheModuleReference()
    {
        // Observe an unloadable fixture: some loader images stay resident even after balanced dlclose.
        string path = FixturePath("lf_ui_lifetime");
        CheckUnloadObservation(path);
        using RustUiLayout layout = new(path);
        Assert.True(IsLoaded(path));
        layout.Dispose();
        Assert.False(IsLoaded(path));
    }

    [Fact]
    public void AbandonedBindingReleasesTheModuleThroughSafeHandleFinalization()
    {
        string path = FixturePath("lf_ui_lifetime");
        CheckUnloadObservation(path);
        WeakReference<RustUiLayout> abandoned = OpenAndAbandon(path);
        CollectAndDrainFinalizers();
        Assert.False(abandoned.TryGetTarget(out _));
        Assert.False(IsLoaded(path));
    }

    [Fact]
    public void DocumentBindingNamesAMissingDocumentExportAndReleasesTheModule()
    {
        string path = FixturePath("lf_ui_missing_batch");
        CheckUnloadObservation(path);
        for (int attempt = 0; attempt < 3; attempt++)
        {
            EntryPointNotFoundException error =
                Assert.Throws<EntryPointNotFoundException>(() => new RustUiDocument(path));
            Assert.Contains("lf_ui_document_abi_version", error.Message, StringComparison.Ordinal);
            Assert.Contains(path, error.Message, StringComparison.Ordinal);
            Assert.False(IsLoaded(path));
        }
    }

    [Fact]
    public void DocumentBindingRejectsAnotherDocumentAbiBeforeCreatingADocument()
    {
        string path = FixturePath("lf_ui_document_wrong_abi");
        CheckUnloadObservation(path);
        for (int attempt = 0; attempt < 3; attempt++)
        {
            NotSupportedException error = Assert.Throws<NotSupportedException>(() => new RustUiDocument(path));
            Assert.Contains($"document ABI {RustUiDocument.EXPECTED_DOCUMENT_ABI_VERSION},", error.Message,
                StringComparison.Ordinal);
            Assert.Contains("reported 98", error.Message, StringComparison.Ordinal);
            Assert.False(IsLoaded(path));
        }
        // The base-ABI check still runs first.
        string wrongBase = FixturePath("lf_ui_wrong_abi");
        NotSupportedException baseError = Assert.Throws<NotSupportedException>(() => new RustUiDocument(wrongBase));
        Assert.Contains("reported 99", baseError.Message, StringComparison.Ordinal);
        Assert.False(IsLoaded(wrongBase));
    }

    [Fact]
    public void DocumentDisposeDestroysBeforeReleasingAndAbandonedDocumentsAreFinalized()
    {
        string library = RustUiDocumentTests.Library;
        RustUiDocument document = new(library, 16);
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene([], out UiSceneInfo info));
        Assert.Equal(0u, info.ItemCount);
        document.Dispose();
        document.Dispose();
        Assert.Throws<ObjectDisposedException>(() => document.ReadScene([], out _));
        Assert.Throws<ObjectDisposedException>(() => document.Apply(0, [], [], [], out _));
        WeakReference<RustUiDocument> abandoned = OpenDocumentAndAbandon(library);
        CollectAndDrainFinalizers();
        Assert.False(abandoned.TryGetTarget(out _));
        using RustUiDocument live = new(library);
        Assert.Equal(UiDocumentStatus.Ok, live.ReadScene([], out _));
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference<RustUiDocument> OpenDocumentAndAbandon(string path)
    {
        RustUiDocument document = new(path);
        Assert.Equal(UiDocumentStatus.Ok,
            document.Apply(0, [TestStyles.Insert(UiNodeRef.None, 4, 4)], new UiNodeId[1],
                new UiSceneCommand[2], out _));
        return new WeakReference<RustUiDocument>(document);
    }

    // Keep the strong reference in a completed stack frame; no sleep or dependence on JIT lifetime extension.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference<RustUiLayout> OpenAndAbandon(string path)
    {
        RustUiLayout layout = new(path);
        Assert.True(IsLoaded(path));
        return new WeakReference<RustUiLayout>(layout);
    }

    private static void CollectAndDrainFinalizers()
    {
        GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
        GC.WaitForPendingFinalizers();
        GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
    }

    private static string FixturePath(string name)
    {
        string extension = OperatingSystem.IsMacOS() ? "dylib" : "so";
        string? directory = Environment.GetEnvironmentVariable("LILYFRAME_RUST_UI_FIXTURE_DIR");
        if (directory is not null && Path.IsPathFullyQualified(directory))
        {
            string path = Path.Combine(directory, $"lib{name}.{extension}");
            if (File.Exists(path))
            {
                return path;
            }
        }
        throw new InvalidOperationException($"Missing native loader fixture '{name}': run scripts/test-rust-ui.sh, " +
            "or set LILYFRAME_RUST_UI_FIXTURE_DIR to the absolute directory holding the compiled fixtures.");
    }

    private static void CheckUnloadObservation(string path)
    {
        Assert.False(IsLoaded(path));
        IntPtr handle = NativeLibrary.Load(path);
        try
        {
            Assert.True(IsLoaded(path)); // Positive control: this image is observable through the given path.
        }
        finally
        {
            NativeLibrary.Free(handle);
        }
        Assert.False(IsLoaded(path));
    }

    private static bool IsLoaded(string path)
    {
        int noLoad = OperatingSystem.IsMacOS() ? RTLD_NOLOAD_DARWIN
            : OperatingSystem.IsLinux() ? RTLD_NOLOAD_LINUX
            : throw new PlatformNotSupportedException("Loader lifetime tests support macOS and Linux only.");
        IntPtr scope = NativeLibrary.GetMainProgramHandle();
        if (NativeLibrary.TryGetExport(scope, "dlopen", out IntPtr open))
        {
            return Probe(scope, open, noLoad, path);
        }
        if (OperatingSystem.IsLinux())
        {
            // Older glibc exposes dlfcn in libdl rather than libc.
            IntPtr libdl = NativeLibrary.Load("libdl.so.2");
            try
            {
                return Probe(libdl, NativeLibrary.GetExport(libdl, "dlopen"), noLoad, path);
            }
            finally
            {
                NativeLibrary.Free(libdl);
            }
        }
        throw new EntryPointNotFoundException("dlopen is required for the native lifetime tests.");
    }

    private static bool Probe(IntPtr scope, IntPtr open, int noLoad, string path)
    {
        DlOpen dlopen = Marshal.GetDelegateForFunctionPointer<DlOpen>(open);
        DlClose dlclose = Marshal.GetDelegateForFunctionPointer<DlClose>(NativeLibrary.GetExport(scope, "dlclose"));
        IntPtr handle = dlopen(path, RTLD_LAZY | noLoad);
        if (handle == IntPtr.Zero)
        {
            return false;
        }
        Assert.Equal(0, dlclose(handle)); // Balance the reference added by the no-load probe itself.
        return true;
    }
}
