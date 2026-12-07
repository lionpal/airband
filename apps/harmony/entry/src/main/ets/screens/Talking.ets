// What the voice is saying, above the buttons, the words lighting up as it says them (FeedView+Bar.swift
// `talkingStatus`). Which part is in view, and where it is split, is the core's (`captionShown`).
import { Caption } from '../core/Caption';
import { Palette, Inter } from '../core/Theme';
import { frosted } from './Marks';

/** How often the words the voice is saying are lit again, in milliseconds. */
const CAPTION_EVERY = 60;

@ComponentV2
export struct CaptionLine {
  @Param caption: Caption | null = null;
  @Local said: string = '';
  @Local coming: string = '';
  private timer: number = -1;

  aboutToAppear(): void {
    this.light();
    this.timer = setInterval(() => this.light(), CAPTION_EVERY);
  }

  aboutToDisappear(): void {
    clearInterval(this.timer);
  }

  light(): void {
    const c = this.caption;
    if (c === null) {
      return;
    }
    const now = c.shown();
    if (now.said != this.said) {
      this.said = now.said;
    }
    if (now.coming != this.coming) {
      this.coming = now.coming;
    }
  }

  build() {
    Text() {
      Span(this.said).fontColor(Palette.ink)
      Span(this.coming).fontColor(Palette.quiet)
    }
    .fontSize(15)
    .fontFamily(Inter.medium)
    .maxLines(2)
    .textAlign(TextAlign.Center)
    .constraintSize({ minHeight: 18 })
    .width('100%')
    .padding({ left: 14, right: 14, top: 4, bottom: 4 })
    .borderRadius(16)
    .backgroundColor(frosted(0.8))
    .accessibilityLevel('no')
  }
}
