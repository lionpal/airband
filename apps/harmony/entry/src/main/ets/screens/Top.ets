// The marks at the top of the chat, beside the name (FeedView+Top.swift `header`, Marks.swift `HomeMark`): the logo,
// which gives way to a house while he is at home with his computers, and the small sign while some of them cannot be
// reached and another can.
import { DeskView } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter } from '../core/Theme';
import { Glyph } from './Marks';

/**
 * The logo; at home, talking straight to the computer (`view.near`), the plane under the waves gives way to a house
 * (media/home_mark: the same three waves, drawn to the measure of the logo).
 */
@ComponentV2
export struct HeaderMark {
  @Param near: boolean = false;

  build() {
    Stack() {
      Image($r('app.media.mark')).width(30).height(30)
        .opacity(this.near ? 0 : 1)
        .animation({ duration: 250, curve: Curve.EaseInOut })
      if (this.near) {
        Image($r('app.media.home_mark')).width(30).height(30)
          .transition(TransitionEffect.OPACITY.animation({ duration: 250, curve: Curve.EaseInOut }))
      }
    }
    .width(30)
    .height(30)
    .borderRadius(7)
    .clip(true)
    .accessibilityText(this.near ? 'On your home network' : '')
  }
}

/**
 * The small sign by the logo while some of his computers cannot be reached and another can: the rest works as usual,
 * so a sign rather than the banner, which is kept for when none can. A tap says which, and tries again.
 */
@ComponentV2
export struct AwaySign {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Local open: boolean = false;

  @Builder
  said() {
    Row({ space: 8 }) {
      Text(this.view !== null ? this.view.cannotReach : '').fontSize(15).fontFamily(Inter.medium).fontColor(Palette.ink)
        .constraintSize({ maxWidth: 248 })
      Glyph($r('app.media.ic_refresh'), 15, Palette.soft)
    }
    .padding(16)
    .accessibilityText((this.view !== null ? this.view.cannotReach : '') + ' Try again.')
    .onClick(() => {
      this.radio!.reconnect();
      this.open = false;
    })
  }

  build() {
    Stack() {
      Glyph($r('app.media.ic_warning'), 17, Palette.ask)
    }
    .width(32)
    .height(40)
    .accessibilityText(this.view !== null ? this.view.cannotReach : '')
    .onClick(() => {
      this.open = true;
    })
    .bindPopup(this.open, {
      builder: this.said,
      placement: Placement.Bottom,
      popupColor: Palette.raised,
      backgroundBlurStyle: BlurStyle.NONE,
      onStateChange: (e) => {
        if (!e.isVisible) {
          this.open = false;
        }
      }
    })
  }
}
