// How big the window opens: 1100 by 760 in the window's own units, so it is that size on a scaled screen too (in raw
// pixels it was two thirds of that at 150%), never more than the screen's work area, and centred.
using System.Runtime.InteropServices;
using Microsoft.UI.Windowing;

namespace Airband;

public sealed partial class MainWindow
{
    /// In the window's units before the screen's scale: 290 of it the list, the rest the chat.
    const int OpenWidth = 1100, MostHeight = 760;

    void FirstSize()
    {
        var work = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var width = Math.Min((int)(OpenWidth * scale), work.Width);
        var height = Math.Min((int)(MostHeight * scale), (int)(work.Height * 0.92));
        AppWindow.MoveAndResize(new Windows.Graphics.RectInt32(work.X + (work.Width - width) / 2, work.Y + (work.Height - height) / 2, width, height));
    }

    /// Shown without being made the active window, and at the back of the others: for development only.
    public void Behind()
    {
        AppWindow.Show(false);
        SetWindowPos(WinRT.Interop.WindowNative.GetWindowHandle(this), new IntPtr(1) /* HWND_BOTTOM */, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 /* NOSIZE NOMOVE NOACTIVATE */);
    }

    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
}
