// A box of the grid that opens its agent's chat from the keyboard and a screen reader as well as a click, as the
// Mac's grid box has its "Open chat" action (AgentGrid.swift): Tab reaches it, Enter or Space opens it, and a screen
// reader hears it as a button and can invoke it. The answers inside it are reached as they always are.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Airband;

sealed partial class OpenableBox : ContentControl
{
    readonly Action open;

    public OpenableBox(Action open)
    {
        this.open = open;
        IsTabStop = true;
        UseSystemFocusVisuals = true;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        VerticalContentAlignment = VerticalAlignment.Stretch;
        CornerRadius = new CornerRadius(16);
    }

    protected override void OnKeyDown(KeyRoutedEventArgs e)
    {
        // only on the box itself: Enter on an answer inside it is that answer's
        if (ReferenceEquals(e.OriginalSource, this) && e.Key is VirtualKey.Enter or VirtualKey.Space)
        {
            e.Handled = true;
            open();
            return;
        }
        base.OnKeyDown(e);
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new Peer(this);

    public void Open() => open();

    sealed partial class Peer(OpenableBox box) : FrameworkElementAutomationPeer(box), IInvokeProvider
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Button;
        protected override string GetClassNameCore() => nameof(OpenableBox);
        protected override bool IsKeyboardFocusableCore() => true;
        protected override object GetPatternCore(PatternInterface pattern) => pattern == PatternInterface.Invoke ? this : base.GetPatternCore(pattern);
        public void Invoke() => box.Open();
    }
}
