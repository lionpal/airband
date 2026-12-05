// A coding tool's mark only when there is a drawing of it, as the Mac's choice cards show one (Choices.swift): a
// card of a tool with none has its name alone, not the terminal an agent's row falls back to.
using Microsoft.UI.Xaml;

namespace Airband;

static partial class AgentMarks
{
    public static FrameworkElement? Drawn(string tool, double size, Windows.UI.Color colour) =>
        ToolOutline(tool) is null ? null : Tool(tool, size, colour);
}
