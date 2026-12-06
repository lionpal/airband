// The keyboard while he talks, as RadioModel+Agents.swift's recordToKeyboard: the core closes the microphone and
// keeps what he said for the box he types in (DeskComposer.IntoBox) rather than sending it; the sound follows.
namespace Airband;

sealed partial class Radio
{
    public void RecordToKeyboard()
    {
        if (View is not { Mic: not uniffi.airband_radio.MicState.Shut }) return;
        Follow(Desk.RecordToKeyboard());
    }
}
