// The app's own log, beside the core's in its folder: never a link or a key, which the core keeps from its own.
namespace Airband;

static class Log
{
    static readonly object gate = new();
    public static void Line(string text)
    {
        try
        {
            lock (gate) File.AppendAllText(Path.Combine(Radio.Folder, "app.log"), $"{DateTime.Now:O} {text}{Environment.NewLine}");
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
