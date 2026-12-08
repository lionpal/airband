// Everything behind one question (Answers.swift's ContextView; Context.kt on Android): what he and the agent said
// just before it, as the core says while this is open (`view.context`), then exactly what the agent wrote, whole and
// selectable, with what came with it, then the same answers. Answering closes it and answers from the chat.
import { ChatMessage } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Lines } from '../core/Lines';
import { Palette, Inter, Words } from '../core/Theme';
import { RoundIcon, Who } from './Marks';
import { Prose } from './Prose';
import { PictureStrip } from './Pictures';
import { AgentFiles, LinkRow } from './LineParts';
import { Answers } from './Messages';

@ComponentV2
export struct ContextPage {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  private scroller: Scroller = new Scroller();
  /** Where the question was last put at the top: what came before it can arrive after the page opens. */
  private placedAt: number = -1;

  aboutToAppear(): void {
    const r = this.radio!;
    r.loadFull(this.m!);
    r.desk.contextOpen(this.m!.id);
    r.refresh();
  }

  aboutToDisappear(): void {
    this.radio!.desk.contextOpen(null);
    this.radio!.refresh();
  }

  before(): Array<ChatMessage> {
    const v = this.radio === null ? null : this.radio.view;
    return v === null || v.context === null ? [] : v.context;
  }

  close(): void {
    Lines.get().showContext(null);
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Column() {
        Row() {
          Row() {
            Who({ who: this.m.writer, textSize: 20, family: Inter.bold, colour: Palette.ink, badge: 28 })
          }
          .layoutWeight(1)
          Stack() {
            RoundIcon($r('app.media.ic_close'), 34, 14, Palette.ink)
          }
          .accessibilityText(Words.feed.close)
          .onClick(() => this.close())
        }
        .width('100%')
        .padding({ left: 20, right: 20, top: 20, bottom: 14 })
        Scroll(this.scroller) {
          Column({ space: 16 }) {
            ForEach(this.before(), (b: ChatMessage) => {
              Column({ space: 4 }) {
                Text(b.from_).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.quiet)
                Prose({ text: b.text, textSize: 17, colour: Palette.soft })
              }
              .width('100%')
              .alignItems(HorizontalAlign.Start)
            }, (b: ChatMessage) => b.id + '/' + b.text.length)
            if (this.m.pictures.length > 0) {
              PictureStrip({ radio: this.radio, m: this.m, tall: 200 })
            }
            if (this.m.files.length > 0) {
              AgentFiles({ radio: this.radio, m: this.m, view: this.radio.view })
            }
            if (this.m.links.length > 0) {
              LinkRow({ radio: this.radio, m: this.m })
            }
            Column() {
              Prose({ text: this.radio.whole(this.m), textSize: 17, colour: Palette.ink, selectable: true })
            }
            .width('100%')
            .alignItems(HorizontalAlign.Start)
            .padding(16)
            .borderRadius(22)
            .backgroundColor(Palette.card)
            .onAreaChange((_: Area, now: Area) => {
              // the question at the top, with what came before it above, to scroll back to
              const y = now.position.y as number;
              if (y != this.placedAt) {
                this.placedAt = y;
                this.scroller.scrollTo({ xOffset: 0, yOffset: y });
              }
            })
          }
          .width('100%')
          .alignItems(HorizontalAlign.Start)
          .padding({ left: 16, right: 16, bottom: 12 })
        }
        .layoutWeight(1)
        .width('100%')
        .align(Alignment.Top)
        .scrollBar(BarState.Off)
        Column({ space: 10 }) {
          // the answers, and the microphone and keyboard for one of his own: each closes this and answers from the
          // chat, aimed at this question
          Answers({ radio: this.radio, m: this.m, after: () => this.close() })
        }
        .width('100%')
        .padding({ left: 16, right: 16, top: 10, bottom: 12 })
      }
      .width('100%')
      .height('100%')
      .backgroundColor(Palette.ground)
    }
  }
}
