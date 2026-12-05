// Small marks that say a count or stand for several things at once, as the Mac's Marks.swift and Messages.swift
// have them: an unread count written as the core writes it ("99+" past 99), and a row of pictures read by a screen
// reader as one thing ("3 pictures").
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

static class Badges
{
    /// A count's badge, or nothing when there is none.
    public static InfoBadge? Count(uint n)
    {
        if (n == 0 && !Many) return null;
        var badge = new InfoBadge();
        Set(badge, n);
        return badge;
    }

    /// Show `n` on a badge, in the core's words: the system's own number while it is written out, the words
    /// themselves past that (an InfoBadge only writes whole numbers).
    public static void Set(InfoBadge badge, uint n)
    {
        if (Many) n += 120;
        var words = AirbandRadioMethods.UnreadCountWords(n);
        if (words == n.ToString())
        {
            badge.ClearValue(Control.TemplateProperty);
            badge.Value = (int)n;
            return;
        }
        badge.Template = Written(words);
    }

    /// Development only: AIRBAND_DEV_TITLE=many writes every count past 99, for a picture of it.
    static readonly bool Many = Environment.GetEnvironmentVariable("AIRBAND_DEV_TITLE")?.Contains("many") == true;

    static readonly Dictionary<string, ControlTemplate> written = [];

    /// The badge's look, with its words in place of a number.
    static ControlTemplate Written(string words)
    {
        if (written.TryGetValue(words, out var t)) return t;
        var text = System.Security.SecurityElement.Escape(words);
        return written[words] = (ControlTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load(
            "<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='InfoBadge'>" +
            "<Border Background='{TemplateBinding Background}' CornerRadius='8' MinWidth='16' Height='16' Padding='4,0'>" +
            $"<TextBlock Text='{text}' Foreground='{{TemplateBinding Foreground}}' FontSize='11' HorizontalAlignment='Center' VerticalAlignment='Center' />" +
            "</Border></ControlTemplate>");
    }
}

/// Several things a screen reader reads as one, by the name it is given (`AutomationProperties.Name`), and not
/// each of them in turn: the Mac's `accessibilityElement(children: .ignore)`.
sealed partial class ReadAsOne : StackPanel
{
    protected override AutomationPeer OnCreateAutomationPeer() => new Peer(this);

    sealed partial class Peer(ReadAsOne owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Image;
        protected override IList<AutomationPeer> GetChildrenCore() => [];
        protected override string GetClassNameCore() => nameof(ReadAsOne);
    }
}
