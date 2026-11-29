using System.Runtime.InteropServices;
using Andruna.Manager.Core.Sysd;

namespace Andruna.Manager.Core.Dialogs;

/// <summary>
/// The Windows file dialog (the Common Item Dialog, <c>IFileOpenDialog</c>
/// and <c>IFileSaveDialog</c>) for a file picker (ADR 0074). It runs in
/// the manager, outside every app container, on a thread of its own (an
/// STA, as the dialog requires), so the manager's windows stay responsive.
/// Only file system paths are returned: the dialog is told to force them.
/// </summary>
public sealed class WindowsFileDialog
{
    private readonly FilePickerPrompt _prompt;
    private readonly TaskCompletionSource<IReadOnlyList<string>?> _done = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private readonly TaskCompletionSource<IntPtr> _shown = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private uint _threadId;
    private volatile bool _closeRequested;

    public WindowsFileDialog(FilePickerPrompt prompt)
    {
        _prompt = prompt;
    }

    /// <summary>The chosen paths, or null when the dialog was closed without a choice.</summary>
    public Task<IReadOnlyList<string>?> Result => _done.Task;

    /// <summary>The dialog's window once it is on screen.</summary>
    public Task<IntPtr> Shown => _shown.Task;

    /// <summary>Opens the dialog; <see cref="Result"/> completes when it closes.</summary>
    public void Start()
    {
        var t = new Thread(Run) { IsBackground = true, Name = "file-picker" };
        t.SetApartmentState(ApartmentState.STA);
        t.Start();
        _ = Task.Run(WatchForWindowAsync);
    }

    /// <summary>Closes the dialog without a choice (sysd cancelled it).</summary>
    public void Close()
    {
        _closeRequested = true;
        if (_shown.Task.IsCompletedSuccessfully)
        {
            Native.PostMessageW(_shown.Task.Result, Native.WM_CLOSE, IntPtr.Zero, IntPtr.Zero);
        }
    }

    private async Task WatchForWindowAsync()
    {
        var start = DateTime.UtcNow;
        while (!_done.Task.IsCompleted && DateTime.UtcNow - start < TimeSpan.FromSeconds(30))
        {
            var tid = Volatile.Read(ref _threadId);
            if (tid != 0 && FindDialog(tid) is { } hwnd and not 0)
            {
                _shown.TrySetResult(hwnd);
                Native.SetForegroundWindow(hwnd);
                if (_closeRequested)
                {
                    Native.PostMessageW(hwnd, Native.WM_CLOSE, IntPtr.Zero, IntPtr.Zero);
                }

                return;
            }

            await Task.Delay(10).ConfigureAwait(false);
        }
    }

    /// <summary>The visible dialog window of the picker's thread.</summary>
    internal static IntPtr FindDialog(uint threadId)
    {
        var found = IntPtr.Zero;
        Native.EnumThreadWindows(threadId, (h, _) =>
        {
            if (Native.IsWindowVisible(h))
            {
                found = h;
                return false;
            }

            return true;
        }, IntPtr.Zero);
        return found;
    }

    private void Run()
    {
        Volatile.Write(ref _threadId, Native.GetCurrentThreadId());
        try
        {
            _done.TrySetResult(Show());
        }
        catch (Exception e) when (e is COMException or InvalidCastException or ArgumentException)
        {
            _done.TrySetResult(null);
        }
        finally
        {
            _shown.TrySetResult(IntPtr.Zero);
        }
    }

    private IReadOnlyList<string>? Show()
    {
        var p = _prompt;
        var save = p.Mode == PickerMode.Create;
        var dialog = (IFileDialog)(save ? (object)new FileSaveDialogCoClass() : new FileOpenDialogCoClass());
        try
        {
            dialog.GetOptions(out var options);
            options |= Fos.ForceFileSystem | Fos.NoChangeDir | Fos.PathMustExist;
            options |= p.Mode switch
            {
                PickerMode.OpenTree => Fos.PickFolders,
                PickerMode.Create => Fos.OverwritePrompt | Fos.StrictFileTypes,
                _ => Fos.FileMustExist | (p.Multiple ? Fos.AllowMultiSelect : 0),
            };
            dialog.SetOptions(options);
            dialog.SetTitle(p.Title);
            dialog.SetOkButtonLabel(p.OkLabel);
            if (p.Mode != PickerMode.OpenTree)
            {
                dialog.SetFileNameLabel(p.FileNameLabel);
                dialog.SetFileTypes(1, [new FilterSpec { Name = p.FilterName, Spec = p.FilterSpec }]);
                dialog.SetFileTypeIndex(1);
            }

            if (p.DefaultExtension is { } ext)
            {
                dialog.SetDefaultExtension(ext);
            }

            if (save && p.SuggestedName.Length > 0)
            {
                dialog.SetFileName(p.SuggestedName);
            }

            if (p.InitialDir.Length > 0 && Directory.Exists(p.InitialDir) &&
                Native.SHCreateItemFromParsingName(p.InitialDir, IntPtr.Zero, typeof(IShellItem).GUID, out var folder) == 0)
            {
                dialog.SetFolder(folder);
                Marshal.ReleaseComObject(folder);
            }

            var hr = dialog.Show(IntPtr.Zero);
            if (hr != 0)
            {
                // Cancelled (HRESULT_FROM_WIN32(ERROR_CANCELLED)) or failed.
                return null;
            }

            if (dialog is IFileOpenDialog open && p.Mode != PickerMode.Create)
            {
                open.GetResults(out var items);
                items.GetCount(out var n);
                var paths = new List<string>((int)n);
                for (uint i = 0; i < n; i++)
                {
                    items.GetItemAt(i, out var item);
                    if (PathOf(item) is { } path)
                    {
                        paths.Add(path);
                    }

                    Marshal.ReleaseComObject(item);
                }

                Marshal.ReleaseComObject(items);
                return paths.Count > 0 ? paths : null;
            }

            dialog.GetResult(out var result);
            var one = PathOf(result);
            Marshal.ReleaseComObject(result);
            return one is null ? null : [one];
        }
        finally
        {
            Marshal.ReleaseComObject(dialog);
        }
    }

    private static string? PathOf(IShellItem item)
    {
        if (item.GetDisplayName(Sigdn.FileSysPath, out var p) != 0 || p == IntPtr.Zero)
        {
            return null;
        }

        try
        {
            return Marshal.PtrToStringUni(p);
        }
        finally
        {
            Marshal.FreeCoTaskMem(p);
        }
    }

    [Flags]
    private enum Fos : uint
    {
        OverwritePrompt = 0x2,
        StrictFileTypes = 0x4,
        NoChangeDir = 0x8,
        PickFolders = 0x20,
        ForceFileSystem = 0x40,
        AllowMultiSelect = 0x200,
        PathMustExist = 0x800,
        FileMustExist = 0x1000,
    }

    private enum Sigdn : uint
    {
        FileSysPath = 0x80058000,
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct FilterSpec
    {
        [MarshalAs(UnmanagedType.LPWStr)]
        public string Name;

        [MarshalAs(UnmanagedType.LPWStr)]
        public string Spec;
    }

    [ComImport]
    [Guid("DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7")]
    private class FileOpenDialogCoClass
    {
    }

    [ComImport]
    [Guid("C0B4E2F3-BA21-4773-8DBA-335EC946EB8B")]
    private class FileSaveDialogCoClass
    {
    }

    [ComImport]
    [Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellItem
    {
        void BindToHandler(IntPtr pbc, [In] ref Guid bhid, [In] ref Guid riid, out IntPtr ppv);

        void GetParent(out IShellItem ppsi);

        [PreserveSig]
        int GetDisplayName(Sigdn sigdnName, out IntPtr ppszName);

        void GetAttributes(uint sfgaoMask, out uint psfgaoAttribs);

        void Compare(IShellItem psi, uint hint, out int piOrder);
    }

    [ComImport]
    [Guid("B63EA76D-1F85-456F-A19C-48159EFA858B")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellItemArray
    {
        void BindToHandler(IntPtr pbc, [In] ref Guid bhid, [In] ref Guid riid, out IntPtr ppvOut);

        void GetPropertyStore(int flags, [In] ref Guid riid, out IntPtr ppv);

        void GetPropertyDescriptionList(IntPtr keyType, [In] ref Guid riid, out IntPtr ppv);

        void GetAttributes(int attribFlags, uint sfgaoMask, out uint psfgaoAttribs);

        void GetCount(out uint pdwNumItems);

        void GetItemAt(uint dwIndex, out IShellItem ppsi);

        void EnumItems(out IntPtr ppenumShellItems);
    }

    [ComImport]
    [Guid("42f85136-db7e-439c-85f1-e4075d135fc8")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IFileDialog
    {
        [PreserveSig]
        int Show(IntPtr parent);

        void SetFileTypes(uint cFileTypes, [In, MarshalAs(UnmanagedType.LPArray)] FilterSpec[] rgFilterSpec);

        void SetFileTypeIndex(uint iFileType);

        void GetFileTypeIndex(out uint piFileType);

        void Advise(IntPtr pfde, out uint pdwCookie);

        void Unadvise(uint dwCookie);

        void SetOptions(Fos fos);

        void GetOptions(out Fos pfos);

        void SetDefaultFolder(IShellItem psi);

        void SetFolder(IShellItem psi);

        void GetFolder(out IShellItem ppsi);

        void GetCurrentSelection(out IShellItem ppsi);

        void SetFileName([MarshalAs(UnmanagedType.LPWStr)] string pszName);

        void GetFileName([MarshalAs(UnmanagedType.LPWStr)] out string pszName);

        void SetTitle([MarshalAs(UnmanagedType.LPWStr)] string pszTitle);

        void SetOkButtonLabel([MarshalAs(UnmanagedType.LPWStr)] string pszText);

        void SetFileNameLabel([MarshalAs(UnmanagedType.LPWStr)] string pszLabel);

        void GetResult(out IShellItem ppsi);

        void AddPlace(IShellItem psi, int fdap);

        void SetDefaultExtension([MarshalAs(UnmanagedType.LPWStr)] string pszDefaultExtension);

        void Close(int hr);

        void SetClientGuid([In] ref Guid guid);

        void ClearClientData();

        void SetFilter(IntPtr pFilter);
    }

    [ComImport]
    [Guid("d57c7288-d4ad-4768-be02-9d969532d960")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IFileOpenDialog : IFileDialog
    {
        [PreserveSig]
        new int Show(IntPtr parent);

        new void SetFileTypes(uint cFileTypes, [In, MarshalAs(UnmanagedType.LPArray)] FilterSpec[] rgFilterSpec);

        new void SetFileTypeIndex(uint iFileType);

        new void GetFileTypeIndex(out uint piFileType);

        new void Advise(IntPtr pfde, out uint pdwCookie);

        new void Unadvise(uint dwCookie);

        new void SetOptions(Fos fos);

        new void GetOptions(out Fos pfos);

        new void SetDefaultFolder(IShellItem psi);

        new void SetFolder(IShellItem psi);

        new void GetFolder(out IShellItem ppsi);

        new void GetCurrentSelection(out IShellItem ppsi);

        new void SetFileName([MarshalAs(UnmanagedType.LPWStr)] string pszName);

        new void GetFileName([MarshalAs(UnmanagedType.LPWStr)] out string pszName);

        new void SetTitle([MarshalAs(UnmanagedType.LPWStr)] string pszTitle);

        new void SetOkButtonLabel([MarshalAs(UnmanagedType.LPWStr)] string pszText);

        new void SetFileNameLabel([MarshalAs(UnmanagedType.LPWStr)] string pszLabel);

        new void GetResult(out IShellItem ppsi);

        new void AddPlace(IShellItem psi, int fdap);

        new void SetDefaultExtension([MarshalAs(UnmanagedType.LPWStr)] string pszDefaultExtension);

        new void Close(int hr);

        new void SetClientGuid([In] ref Guid guid);

        new void ClearClientData();

        new void SetFilter(IntPtr pFilter);

        void GetResults(out IShellItemArray ppenum);

        void GetSelectedItems(out IShellItemArray ppsai);
    }

    private static class Native
    {
        public const uint WM_CLOSE = 0x0010;

        public delegate bool EnumWindowsProc(IntPtr hwnd, IntPtr lParam);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool EnumThreadWindows(uint threadId, EnumWindowsProc callback, IntPtr lParam);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool IsWindowVisible(IntPtr hwnd);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool SetForegroundWindow(IntPtr hwnd);

        [DllImport("kernel32.dll")]
        public static extern uint GetCurrentThreadId();

        [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = true)]
        public static extern int SHCreateItemFromParsingName(string path, IntPtr pbc, [In] in Guid riid, out IShellItem item);
    }
}
