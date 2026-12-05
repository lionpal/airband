// Whether he reads every message whole rather than its short form: Settings' "Show whole messages", kept as he
// left it the next time the app opens, as on the Mac. A long message's own button turns it the other way.
namespace Airband;

static class ShowWhole
{
    static readonly string file = Path.Combine(Radio.Folder, "show-whole");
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
