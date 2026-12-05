// Whether the grid of agents at work is up in place of the chat: the toolbar's button and Ctrl+G turn it, and it
// stays as he left it the next time the app opens, as on the Mac.
namespace Airband;

static class GridShown
{
    static readonly string file = Path.Combine(Radio.Folder, "grid-on");
    static bool on = File.Exists(file);
    public static event Action? Changed;

    public static bool On
    {
        get => on;
        set
        {
            if (on == value) return;
            on = value;
            try
            {
                if (on) File.WriteAllText(file, ""); else File.Delete(file);
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            Changed?.Invoke();
        }
    }
}
