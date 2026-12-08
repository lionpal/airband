// What the chat says about what is not on screen (FeedView.swift, Messages.swift): "3 need you" for questions
// scrolled away, and the line under the chat for a message he opened (from a notification) that it does not have.
import { DeskOpening, OpeningState_CatchingUp, OpeningState_Gone } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { Glyph } from './Marks';

/** "3 need you": what waits on him and is scrolled away, in amber, floating under the teams. A tap goes to the
 * nearest of them. */
@ComponentV2
export struct NeedsYouBubble {
  @Param count: number = 0;
  @Event go: () => void = () => {};

  words(): string {
    return this.count.toString() + ' need' + (this.count == 1 ? 's' : '') + ' you';
  }

  build() {
    Row({ space: 6 }) {
      Glyph($r('app.media.ic_back_hand'), 13, Palette.ask)
      Text(this.words()).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.ask)
    }
    .height(30)
    .padding({ left: 14, right: 14 })
    .borderRadius(15)
    .backgroundColor(alpha(Palette.card, 0.92))
    .border({ width: 1.5, color: Palette.ask, radius: 15 })
    .shadow({ radius: 8, color: alpha('#000000', 0.35), offsetY: 2 })
    .accessibilityText(this.words() + '. Go to the nearest.')
    .onClick(() => this.go())
  }
}

/** The message he opened, while the chat has not got it yet, or when it is not there to have. */
@ComponentV2
export struct OpeningLine {
  @Param radio: Radio | null = null;
  @Param opening: DeskOpening | null = null;

  build() {
    if (this.opening !== null) {
      if (this.opening.state instanceof OpeningState_CatchingUp) {
        Row({ space: 8 }) {
          LoadingProgress().width(14).height(14).color(Palette.quiet)
          Text(Words.feed.catchingUp).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet)
        }
        .width('100%')
        .justifyContent(FlexAlign.Center)
      } else if (this.opening.state instanceof OpeningState_Gone) {
        Text((this.opening.state as OpeningState_Gone).said)
          .fontSize(13)
          .fontFamily(Inter.regular)
          .fontColor(Palette.quiet)
          .textAlign(TextAlign.Center)
          .width('100%')
          .onClick(() => this.radio!.closeOpening())
      }
    }
  }
}
