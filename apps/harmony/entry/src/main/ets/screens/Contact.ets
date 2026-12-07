// Writing to the person who makes airband, from the end of every list he picks from and from Settings
// (Contact.swift). Who and what the message starts with are the core's; this opens a new text message with them in
// the phone's Messages app.
import { ContactNote } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter } from '../core/Theme';

/** A new text message to him, filled in. */
export function writeTo(radio: Radio, note: ContactNote): void {
  const body = note.body.length > 0 ? '?body=' + encodeURIComponent(note.body) : '';
  Platform.open(radio.abilityContext(), 'sms:' + encodeURIComponent(note.to) + body);
}

/**
 * A row that opens a new text message to the person who makes airband: the one the core says for the list it ends,
 * or nothing when this build names no one. Under a list of cards it is a quiet link.
 */
@ComponentV2
export struct ContactRow {
  @Param radio: Radio | null = null;
  @Param note: ContactNote | null = null;

  build() {
    if (this.note !== null) {
      Text(this.note.label)
        .fontSize(15)
        .fontFamily(Inter.semibold)
        .fontColor(Palette.quiet)
        .width('100%')
        .constraintSize({ minHeight: 36 })
        .padding({ left: 2, right: 2 })
        .onClick(() => writeTo(this.radio!, this.note!))
    }
  }
}
