// The bars above and below a picture shown full screen (Pictures.swift's ViewerTopBar and ViewerReplyBar), shared
// by the viewer and the pen (Markup.ets): a round symbol for the bar above, and under it the microphone and the
// keyboard that start his message about the picture.

import { ButtonWords, ChatMessage, MicState, labelWords } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, alpha } from '../core/Theme';
import { Glyph } from './Marks';

/** What the microphone and the keyboard under a picture do: start his message about it. */
export enum ReplyWay {
  Talk,
  Type
}

/** A round symbol in a picture's bar, raised as the app's small buttons are, with a finger's worth around it. */
@Builder
export function ViewerGlyph(icon: Resource, on: boolean) {
  Stack() {
    // an icon's tint is not redrawn when it changes: each look is its own node
    if (on) {
      Stack() {
        Glyph(icon, 18, Palette.ground)
      }
      .width(40)
      .height(40)
      .borderRadius(20)
      .backgroundColor(Palette.ink)
    } else {
      Stack() {
        Glyph(icon, 18, Palette.ink)
      }
      .width(40)
      .height(40)
      .borderRadius(20)
      .backgroundColor(Palette.raised)
    }
  }
  .width(50)
  .height(52)
}

/**
 * The bar under a picture shown full screen: the microphone, and the keyboard to its right. With several
 * pictures, which one is shown, above them.
 */
@ComponentV2
export struct ViewerReplyBar {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @Param count: number = 0;
  @Param shown: number = 0;
  @Event start: (way: ReplyWay) => void = (way: ReplyWay) => {};

  /** The listening model he chose is getting ready and nothing else can hear him: it opens nothing, and looks it. */
  waiting(): boolean {
    const v = this.radio!.view;
    return v !== null && !v.micOpens && v.mic == MicState.Shut;
  }

  dots(): number[] {
    const all: number[] = [];
    for (let i = 0; i < this.count; i++) {
      all.push(i);
    }
    return all;
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Column({ space: 10 }) {
        if (this.count > 1) {
          Row({ space: 7 }) {
            ForEach(this.dots(), (_n: number, i: number) => {
              Circle().width(7).height(7).fill(alpha(Palette.ink, i == this.shown ? 0.9 : 0.3))
            }, (_n: number, i: number) => i + '/' + (i == this.shown))
          }
        }
        Row({ space: 22 }) {
          // as wide as the keyboard, so the microphone is in the middle
          Column().width(56).height(56)
          Stack() {
            if (this.waiting()) {
              Glyph($r('app.media.ic_mic'), 28, Palette.soft)
            } else {
              Glyph($r('app.media.ic_mic'), 28, Palette.ground)
            }
          }
          .width(76)
          .height(76)
          .borderRadius(38)
          .backgroundColor(this.waiting() ? Palette.raised : Palette.ink)
          .accessibilityText(this.m.his ? labelWords(ButtonWords.Talk) : 'Talk to ' + this.m.from_ + ' about this picture')
          .onClick(() => {
            if (!this.waiting()) {
              this.start(ReplyWay.Talk);
            }
          })
          Stack() {
            Glyph($r('app.media.ic_keyboard'), 22, Palette.ink)
          }
          .width(56)
          .height(56)
          .borderRadius(28)
          .backgroundColor(Palette.raised)
          .accessibilityText('Type')
          .onClick(() => this.start(ReplyWay.Type))
        }
      }
      .width('100%')
      .padding({ top: 12, bottom: 8 })
      .backgroundColor(Palette.ground)
      .border({ width: { top: 1 }, color: Palette.raised })
      .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
    }
  }
}
