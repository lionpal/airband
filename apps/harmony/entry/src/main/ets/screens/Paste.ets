// What he copied (Paste.swift): a small paste button over the + while the clipboard holds something he has not
// pasted, and the chip of what he pasted by the box until it goes with his next message. The core says when each
// shows and joins what he pasted to his words. The paste button is the system's own, so reading the clipboard
// asks nothing.

import { DeskPasted, NoteLevel } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { pasteNow, putPasteAside, unpaste } from '../core/Clipboard';
import { Palette, Inter, Words } from '../core/Theme';
import { Glyph, frosted } from './Marks';

/** The paste button: the system's own, round. A long press puts it aside until the clipboard changes. */
@ComponentV2
export struct PasteOffer {
  @Param radio: Radio | null = null;

  @Builder
  hideMenu() {
    Menu() {
      MenuItem({ content: Words.composer.hide }).onClick(() => putPasteAside(this.radio!))
    }
  }

  build() {
    Stack() {
      PasteButton({ icon: PasteIconStyle.LINES, buttonType: ButtonType.Circle })
        .width(40)
        .height(40)
        .iconSize(18)
        .iconColor(Palette.ink)
        .backgroundColor(Palette.raised)
        .onClick((event: ClickEvent, result: PasteButtonOnClickResult) => {
          if (result == PasteButtonOnClickResult.SUCCESS) {
            pasteNow(this.radio!).catch(() => this.radio!.tell('What you copied couldn’t be pasted.', NoteLevel.Error));
          }
        })
    }
    .width(40)
    .height(40)
    .accessibilityText(Words.composer.paste)
    .accessibilityDescription(Words.composer.pasteDoes)
    .bindContextMenu(this.hideMenu(), ResponseType.LongPress)
  }
}

/** What he pasted, by the box: its host or first line, and a cross to take it off. Alone, an arrow sends it. */
@ComponentV2
export struct PastedChip {
  @Param radio: Radio | null = null;
  @Param pasted: DeskPasted | null = null;
  /** Its own send button, as the tray's: hidden while the microphone or the text box sends it along. */
  @Param sends: boolean = false;

  build() {
    if (this.radio !== null && this.pasted !== null) {
      Row({ space: 10 }) {
        Row({ space: 8 }) {
          if (this.pasted.link) {
            Glyph($r('app.media.ic_link'), 16, Palette.soft)
          } else {
            Glyph($r('app.media.ic_paste'), 16, Palette.soft)
          }
          Text(this.pasted.shown).fontSize(15).fontFamily(Inter.medium).fontColor(Palette.ink).maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis }).flexShrink(1)
          // the cross that takes it off, a finger's worth to hit
          Stack() {
            Stack() {
              Row().width(10).height(2).borderRadius(1).backgroundColor(Palette.ink).rotate({ angle: 45 })
              Row().width(10).height(2).borderRadius(1).backgroundColor(Palette.ink).rotate({ angle: -45 })
            }
            .width(22)
            .height(22)
            .borderRadius(11)
            .backgroundColor(Palette.raised)
          }
          .width(36)
          .height(36)
          .accessibilityText(Words.composer.remove)
          .onClick(() => unpaste(this.radio!))
        }
        .height(44)
        .padding({ left: 14, right: 2 })
        .borderRadius(22)
        .backgroundColor(frosted(0.8))
        .flexShrink(1)
        .accessibilityText(this.pasted.link ? Words.composer.link : Words.composer.pastedText)
        Blank()
        if (this.sends) {
          Stack() {
            Glyph($r('app.media.ic_arrow_up'), 22, Palette.ground)
          }
          .width(46)
          .height(46)
          .borderRadius(23)
          .backgroundColor(Palette.ink)
          .accessibilityText('Send what you pasted')
          .onClick(() => {
            this.radio!.send('');
          })
        }
      }
      .width('100%')
      .padding({ left: 16, right: 16 })
    }
  }
}
