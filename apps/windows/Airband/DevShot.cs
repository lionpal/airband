// Development only: with AIRBAND_DEV_SHOT set to a folder, a button no one sees (1 by 1, found by its name, "dev
// shot", through UI Automation) draws the window's content into a PNG there, and each popup open over it (the
// picture viewer, a flyout) into one of its own. For checking a copy driven in development when the screen's own
// pictures (tools\shot.ps1) come back black, as they do while Windows is not drawing the window.
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;

namespace Airband;

static class DevShot
{
    static readonly string? folder = Environment.GetEnvironmentVariable("AIRBAND_DEV_SHOT");
    static int taken;

    public static void Hook(Panel root)
    {
        if (string.IsNullOrEmpty(folder)) return;
        var button = new Button { Width = 1, Height = 1, MinWidth = 1, MinHeight = 1, Padding = new Thickness(0), Opacity = 0, IsTabStop = false, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, "dev shot");
        button.Click += async (_, _) => await Take(root);
        Grid.SetRowSpan(button, 9);
        root.Children.Add(button);
    }

    static async Task Take(FrameworkElement root)
    {
        taken++;
        Directory.CreateDirectory(folder!);
        await Save(root, Path.Combine(folder!, $"shot-{taken}.png"));
        var i = 0;
        foreach (var popup in VisualTreeHelper.GetOpenPopupsForXamlRoot(root.XamlRoot))
            if (popup.Child is FrameworkElement over && over.ActualWidth > 0 && over.ActualHeight > 0) await Save(over, Path.Combine(folder!, $"shot-{taken}-popup-{++i}.png"));
    }

    static async Task Save(UIElement what, string path)
    {
        try
        {
            var bitmap = new RenderTargetBitmap();
            await bitmap.RenderAsync(what);
            var pixels = (await bitmap.GetPixelsAsync()).ToArray();
            // over the app's own ground: the window's see-through backdrop is not drawn into it
            var ground = Palette.Ground;
            for (var i = 0; i < pixels.Length; i += 4)
            {
                var clear = 255 - pixels[i + 3];
                pixels[i] = (byte)(pixels[i] + ground.B * clear / 255);
                pixels[i + 1] = (byte)(pixels[i + 1] + ground.G * clear / 255);
                pixels[i + 2] = (byte)(pixels[i + 2] + ground.R * clear / 255);
                pixels[i + 3] = 255;
            }
            using var stream = new InMemoryRandomAccessStream();
            var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
            encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied, (uint)bitmap.PixelWidth, (uint)bitmap.PixelHeight, 96, 96, pixels);
            await encoder.FlushAsync();
            var bytes = new byte[stream.Size];
            using var reader = new DataReader(stream.GetInputStreamAt(0));
            await reader.LoadAsync((uint)stream.Size);
            reader.ReadBytes(bytes);
            await File.WriteAllBytesAsync(path, bytes);
            Log.Line($"dev shot: {path}");
        }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or ArgumentException or IOException) { Log.Line($"dev shot: {what.GetType().Name}: {e.Message}"); }
    }
}
