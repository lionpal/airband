// One message in the chat, each kind drawn its own way, as Messages.swift and Answers.swift draw them: a report, a
// question, something he said, and something of his that has not gone yet.
import {
  ChatMessage, DeskOutgoing, DeskTake, DeskAsk, DeskChoice, DeskWorker, DeskWhole_Failed, LineMark_Unjudged, Fold,
  Stage, AnswerButton, Tapped_YourCall, Tapped_Allow, Tapped_Deny, answerButtons, workingWords
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { AgentBadge, BadgePile, Glyph, LineHead, RoundIcon, Who } from './Marks';
import { Prose, ProseLine } from './Prose';
import { PictureStrip, SentFiles } from './Pictures';
import { AnswerApart, apartAgent } from './TakeOver';

/** Something an agent reported: who, its line, and a button to see everything it wrote. A tap picks it. */
@ComponentV2
export struct Report {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;

  picked(): boolean {
    const r = this.radio;
    return r !== null && r.view !== null && this.m !== null && r.view.composer.picked == this.m.id;
  }

  whole(): boolean {
    const r = this.radio;
    const m = this.m;
    if (r === null || m === null) {
      return false;
    }
    const chosen = r.chosenWhole.get(m.id);
    if (chosen !== undefined) {
      return chosen;
    }
    return m.starts == Fold.Open || r.showWhole;
  }

  unshortened(): boolean {
    const m = this.m;
    return m !== null && m.marks.some((k) => k instanceof LineMark_Unjudged) && (m.long || m.text.length > 280);
  }

  failed(): string | null {
    const r = this.radio;
    const m = this.m;
    if (r === null || r.view === null || m === null) {
      return null;
    }
    const w = r.view.whole.get(m.id);
    if (w !== undefined && w instanceof DeskWhole_Failed) {
      return (w as DeskWhole_Failed).why;
    }
    return null;
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Column({ space: 5 }) {
        Row() {
          LineHead({ m: this.m })
        }
        .onClick(() => this.radio!.look(null, this.m!.agent))

        Row({ space: 6 }) {
          Column() {
            if (this.whole()) {
              Prose({ text: this.radio.whole(this.m), textSize: 17, colour: Palette.ink })
            } else {
              ProseLine({ text: this.m.text, textSize: 17, colour: Palette.soft, lines: this.unshortened() ? 5 : -1 })
            }
          }
          .flexShrink(1)
          .alignItems(HorizontalAlign.Start)
          .onClick(() => this.radio!.pick(this.picked() ? null : this.m!.id))

          if (this.m.long || this.unshortened()) {
            Stack() {
              Glyph(this.whole() ? $r('app.media.ic_expand_less') : $r('app.media.ic_expand_more'), 18, Palette.quiet)
            }
            .width(30)
            .height(30)
            .borderRadius(15)
            .backgroundColor(Palette.field)
            .onClick(() => {
              const open = !this.whole();
              this.radio!.setChosenWhole(this.m!.id, open);
              if (open) {
                this.radio!.loadFull(this.m!);
              }
            })
          }
        }
        .alignItems(VerticalAlign.Bottom)

        // the pictures the agent meant him to see, under its words
        if (this.m.pictures.length > 0) {
          PictureStrip({ radio: this.radio, m: this.m, tall: 150 })
        }

        if (this.whole() && this.failed() !== null) {
          Row({ space: 10 }) {
            Text(Words.feed.wholeFailed + ' ' + this.failed()).fontSize(13).fontColor(Palette.ask).fontFamily(Inter.regular)
              .flexShrink(1)
            Text(Words.feed.tryAgain).fontSize(13).fontColor(Palette.ink).fontFamily(Inter.semibold)
              .onClick(() => this.radio!.loadFull(this.m!))
          }
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 6, right: 6, top: this.picked() ? 8 : 0, bottom: this.picked() ? 8 : 0 })
      .backgroundColor(this.picked() ? Palette.card : Color.Transparent)
      .borderRadius(16)
    }
  }
}

/**
 * A question. While it is open it has an amber edge and its answers as buttons; once answered it folds down to the
 * question alone. A tap on the sentence picks it: what he says or types next is its answer.
 */
@ComponentV2
export struct Question {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;

  picked(): boolean {
    const r = this.radio;
    return r !== null && r.view !== null && this.m !== null && r.view.composer.picked == this.m.id;
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Stack({ alignContent: Alignment.TopEnd }) {
        Column({ space: this.m.open ? 12 : 6 }) {
          Row() {
            LineHead({ m: this.m })
          }
          .onClick(() => this.radio!.look(null, this.m!.agent))

          Row() {
            ProseLine({
              text: this.m.text,
              textSize: this.m.open ? 18 : 16,
              colour: this.m.open ? Palette.ink : Palette.soft,
              base: this.m.open ? Inter.semibold : Inter.regular,
              lines: this.m.starts == Fold.Folded && this.m.permission ? 3 : -1
            })
          }
          .width('100%')
          .padding({ right: this.m.open ? 72 : 0 })
          .onClick(() => {
            if (this.m!.open) {
              this.radio!.pick(this.picked() ? null : this.m!.id);
            }
          })

          if (this.m.open) {
            Answers({ radio: this.radio, m: this.m })
          }
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding({ left: 16, right: 16, top: 14, bottom: this.m.open ? 14 : 12 })

        if (this.m.open) {
          // the way to let it go unanswered
          Stack() {
            RoundIcon($r('app.media.ic_close'), 28, 14, Palette.soft)
          }
          .width(44)
          .height(44)
          .margin({ right: 4 })
          .onClick(() => this.radio!.dismiss(this.m!))
        }
      }
      .width('100%')
      .backgroundColor(Palette.card)
      .borderRadius(24)
      .border({
        width: this.picked() ? 2 : (this.m.open ? 1 : 0),
        color: this.picked() ? Palette.ink : alpha(Palette.ask, 0.45),
        radius: 24
      })
    }
  }
}

/**
 * The answer row under a question, as the core gives it: the agent's choices, then the small one that hands the
 * decision back to the agent. A request for leave has its own two: Allow large and green, Deny small at the side.
 */
@ComponentV2
export struct Answers {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @Local marked: Array<number> = [];

  row(): Array<AnswerButton> {
    const m = this.m;
    return m === null ? [] : answerButtons(m.permission, m.options, m.recommended);
  }

  buttons(): Array<AnswerButton> {
    return this.row().filter((b) => !(b.tapped instanceof Tapped_YourCall));
  }

  handBack(): AnswerButton | null {
    const b = this.row().find((b) => b.tapped instanceof Tapped_YourCall);
    return b === undefined ? null : b;
  }

  allow(): AnswerButton | null {
    const b = this.row().find((b) => b.tapped instanceof Tapped_Allow);
    return b === undefined ? null : b;
  }

  deny(): AnswerButton | null {
    const b = this.row().find((b) => b.tapped instanceof Tapped_Deny);
    return b === undefined ? null : b;
  }

  tap(b: AnswerButton): void {
    this.radio!.tap(this.m!, b.tapped);
  }

  stacked(): boolean {
    const bs = this.buttons();
    return bs.length > 2 || bs.some((b) => b.words.length > 16);
  }

  @Builder
  choice(b: AnswerButton, grow: boolean) {
    Text(b.words)
      .fontSize(15)
      .fontFamily(Inter.semibold)
      .fontColor(b.recommended ? Palette.ground : Palette.ink)
      .textAlign(TextAlign.Center)
      .maxLines(2)
      .constraintSize({ minHeight: 46 })
      .padding({ left: 12, right: 12, top: 6, bottom: 6 })
      .backgroundColor(b.recommended ? Palette.signal : Palette.raised)
      .borderRadius(16)
      .layoutWeight(grow ? 1 : 0)
      .width(grow ? undefined : '100%')
      .onClick(() => this.tap(b))
  }

  @Builder
  respond(wide: boolean) {
    Row({ space: 8 }) {
      Glyph($r('app.media.ic_mic'), 18, wide ? Palette.ground : Palette.ink)
      if (wide) {
        Text(Words.feed.respond).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ground)
      }
    }
    .justifyContent(FlexAlign.Center)
    .height(46)
    .width(wide ? undefined : 46)
    .layoutWeight(wide ? 1 : 0)
    .backgroundColor(wide ? Palette.ink : Palette.raised)
    .borderRadius(16)
    .onClick(() => {
      this.radio!.pick(this.m!.id);
      this.radio!.talk(null);
    })
    Stack() {
      Glyph($r('app.media.ic_keyboard'), 20, Palette.ink)
    }
    .width(46)
    .height(46)
    .backgroundColor(Palette.raised)
    .borderRadius(16)
    .onClick(() => {
      this.radio!.pick(this.m!.id);
      this.radio!.typeNow = true;
    })
  }

  @Builder
  yourCall(b: AnswerButton) {
    Text(b.stacked !== null ? b.stacked : b.words)
      .fontSize(12)
      .fontFamily(Inter.bold)
      .fontColor(Palette.ink)
      .textAlign(TextAlign.Center)
      .width(46)
      .height(46)
      .backgroundColor(Palette.raised)
      .borderRadius(16)
      .onClick(() => this.tap(b))
  }

  build() {
    if (this.m !== null) {
      if (apartAgent(this.radio, this.m) !== null) {
        // an answer from here would not count: take it over and answer, or answer on the computer
        AnswerApart({ radio: this.radio, m: this.m }) {
          this.respond(true)
        }
      } else if (this.m.permission && this.allow() !== null && this.deny() !== null) {
        Row({ space: 10 }) {
          Text(this.allow()!.words)
            .fontSize(16)
            .fontFamily(Inter.bold)
            .fontColor(Palette.ground)
            .textAlign(TextAlign.Center)
            .height(50)
            .layoutWeight(1)
            .backgroundColor(Palette.signal)
            .borderRadius(16)
            .onClick(() => this.tap(this.allow()!))
          Text(this.deny()!.words)
            .fontSize(13)
            .fontFamily(Inter.semibold)
            .fontColor(Palette.soft)
            .textAlign(TextAlign.Center)
            .constraintSize({ minWidth: 50 })
            .height(50)
            .padding({ left: 12, right: 12 })
            .backgroundColor(Palette.raised)
            .borderRadius(16)
            .onClick(() => this.tap(this.deny()!))
        }
        .width('100%')
      } else if (this.m.multiple && this.buttons().length > 0) {
        Column({ space: 10 }) {
          ForEach(this.buttons(), (b: AnswerButton, i: number) => {
            Row({ space: 10 }) {
              Glyph(this.marked.includes(i) ? $r('app.media.ic_check_circle') : $r('app.media.ic_circle'), 20,
                this.marked.includes(i) ? Palette.signal : Palette.quiet)
              Text(b.words).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(2).flexShrink(1)
            }
            .width('100%')
            .constraintSize({ minHeight: 46 })
            .padding({ left: 14, right: 14, top: 6, bottom: 6 })
            .backgroundColor(Palette.raised)
            .borderRadius(16)
            .onClick(() => {
              this.marked = this.marked.includes(i) ? this.marked.filter((x) => x != i) : this.marked.concat([i]);
            })
          })
          Row({ space: 10 }) {
            Text(Words.feed.send)
              .fontSize(16)
              .fontFamily(Inter.bold)
              .fontColor(this.marked.length == 0 ? Palette.quiet : Palette.ground)
              .textAlign(TextAlign.Center)
              .height(46)
              .layoutWeight(1)
              .backgroundColor(this.marked.length == 0 ? Palette.raised : Palette.signal)
              .borderRadius(16)
              .onClick(() => {
                if (this.marked.length > 0) {
                  this.radio!.pickSeveral(this.m!, this.marked.slice().sort((a, b) => a - b));
                  this.marked = [];
                }
              })
            if (this.handBack() !== null) {
              this.respond(false)
              this.yourCall(this.handBack()!)
            }
          }
          .width('100%')
        }
      } else if (this.stacked()) {
        Column({ space: 10 }) {
          ForEach(this.buttons().slice(0, this.buttons().length - 1), (b: AnswerButton) => {
            this.choice(b, false)
          })
          Row({ space: 10 }) {
            this.choice(this.buttons()[this.buttons().length - 1], true)
            if (this.handBack() !== null) {
              this.respond(false)
              this.yourCall(this.handBack()!)
            }
          }
          .width('100%')
        }
      } else {
        Row({ space: 10 }) {
          ForEach(this.buttons(), (b: AnswerButton) => {
            this.choice(b, true)
          })
          if (this.handBack() !== null) {
            this.respond(this.buttons().length == 0)
            this.yourCall(this.handBack()!)
          }
        }
        .width('100%')
      }
    }
  }
}

/** Something he said: on the right, ink on light, with who it went to above it and how far it got below. */
@ComponentV2
export struct Mine {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @Param follows: boolean = false;
  @Local open: boolean = false;

  latestLine(): string | null {
    const r = this.radio;
    const m = this.m;
    if (r === null || r.view === null || m === null) {
      return null;
    }
    const d = r.view.latest;
    if (d === null || d.message != m.id) {
      return null;
    }
    if (d.sending) {
      return Words.desk.sending;
    }
    if (d.readAt !== null) {
      const at = new Date(d.readAt);
      const mm = at.getMinutes();
      return Words.desk.readAt + ' ' + at.getHours().toString() + ':' + (mm < 10 ? '0' : '') + mm.toString();
    }
    return Words.desk.delivered;
  }

  read(): boolean {
    const r = this.radio;
    return r !== null && r.view !== null && r.view.latest !== null && r.view.latest.readAt !== null;
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Column({ space: 3 }) {
        if (!this.follows && this.m.to.length > 0) {
          Row({ space: 5 }) {
            Text(Words.feed.to).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.quiet)
            if (this.m.reader !== null) {
              Who({ who: this.m.reader, textSize: 12, badge: 16 })
            } else {
              if (this.m.badge.length > 0) {
                AgentBadge({ text: this.m.badge, colour: this.m.colour, side: 16 })
              }
              Text(this.m.to.join(', ')).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.quiet).maxLines(1)
            }
          }
          .height(26)
          .onClick(() => {
            if (this.m!.toAgents.length == 1) {
              this.radio!.look(null, this.m!.toAgents[0]);
            }
          })
        } else if (!this.follows && this.m.sending) {
          Blank().height(26)
        }
        if (this.m.queued) {
          Row() {
            Text(Words.desk.waitingTurn).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.quiet)
            Text(' · ' + Words.desk.takeBack).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.soft)
          }
          .height(28)
          .onClick(() => this.radio!.unsend(this.m!))
        }
        if (this.m.heldThere) {
          Text(Words.desk.heldThere).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.quiet).height(28)
        }
        // what he attached sits over his words, its right edge on theirs
        if (this.m.pictures.length > 0) {
          PictureStrip({ radio: this.radio, m: this.m, tall: this.m.pictures.length == 1 && this.m.pictures[0].height > this.m.pictures[0].width ? 160 : 120 })
        }
        if (this.m.files.length > 0) {
          SentFiles({ files: this.m.files })
        }
        if (this.m.text.length > 0 || (this.m.pictures.length == 0 && this.m.files.length == 0)) {
        Column() {
          Text(this.open ? this.radio.whole(this.m) : this.m.text)
            .fontSize(16)
            .fontFamily(Inter.medium)
            .fontColor(Palette.ground)
            .maxLines(this.open ? 100000 : 5)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          if (this.m.long) {
            Glyph(this.open ? $r('app.media.ic_expand_less') : $r('app.media.ic_expand_more'), 16, alpha(Palette.ground, 0.45))
          }
        }
        .alignItems(HorizontalAlign.End)
        .padding({ left: 14, right: 14, top: 9, bottom: 9 })
        .backgroundColor(Palette.ink)
        .borderRadius({ topLeft: 18, bottomLeft: 18, bottomRight: 6, topRight: 18 })
        .opacity(this.m.queued || this.m.heldThere ? 0.6 : 1)
        .onClick(() => {
          if (!this.open && this.m!.long) {
            this.radio!.loadFull(this.m!);
          }
          this.open = !this.open;
        })
        }
        if (this.latestLine() !== null) {
          Row({ space: 4 }) {
            if (this.read()) {
              Glyph($r('app.media.ic_check_circle'), 11, alpha(Palette.signal, 0.85))
            }
            Text(this.latestLine()).fontSize(11).fontFamily(Inter.medium)
              .fontColor(this.read() ? alpha(Palette.signal, 0.85) : Palette.dim)
          }
          .height(14)
        }
      }
      .width('100%')
      .padding({ left: 50 })
      .alignItems(HorizontalAlign.End)
    }
  }
}

/** Something he sent that is on its way or was not delivered: why, in the core's line, and what he can do. */
@ComponentV2
export struct Unsent {
  @Param radio: Radio | null = null;
  @Param o: DeskOutgoing | null = null;
  @Local open: boolean = false;

  build() {
    if (this.radio !== null && this.o !== null) {
      Column({ space: 5 }) {
        Text(this.o.shown)
          .fontSize(16)
          .fontFamily(Inter.medium)
          .fontColor(Palette.ground)
          .maxLines(this.open ? 100000 : 5)
          .padding({ left: 14, right: 14, top: 9, bottom: 9 })
          .backgroundColor(alpha(Palette.ink, this.o.notDelivered === null ? 0.45 : 0.3))
          .borderRadius(18)
          .onClick(() => {
            this.open = !this.open;
          })
        if (this.o.notDelivered !== null) {
          Text(this.o.notDelivered).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.ask).textAlign(TextAlign.End)
          Row({ space: 18 }) {
            Text(Words.composer.delete_).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.quiet)
              .onClick(() => this.radio!.discardUnsent(this.o!))
            Text(Words.composer.tryAgain).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
              .onClick(() => this.radio!.sendAgain(this.o!))
          }
        } else if (this.o.stage == Stage.Left) {
          Text(Words.composer.waitingForComputer).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet)
        } else if (this.o.trying !== null) {
          Text(this.o.trying).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet).textAlign(TextAlign.End)
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.End)
    }
  }
}

/** Something he said aloud that was not heard, or was heard and not sent: one line from the core, and what to do. */
@ComponentV2
export struct TakeBanner {
  @Param radio: Radio | null = null;
  @Param take: DeskTake | null = null;

  build() {
    if (this.radio !== null && this.take !== null) {
      Column({ space: 5 }) {
        Text(this.take.line).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.ask).textAlign(TextAlign.End)
        Row({ space: 18 }) {
          Text(Words.composer.delete_).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.quiet)
            .onClick(() => this.radio!.discardTake(this.take!.id))
          if (!this.take.busy) {
            Text(Words.composer.tryAgain).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
              .onClick(() => this.radio!.takeAgain(this.take!.id))
          }
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.End)
      .padding({ left: 14, right: 14, top: 9, bottom: 9 })
      .backgroundColor(alpha(Palette.ink, 0.08))
      .borderRadius(18)
    }
  }
}

/** His words could not be placed: who are they for? One tap sends them; the cross lets them go. */
@ComponentV2
export struct AskCard {
  @Param radio: Radio | null = null;
  @Param ask: DeskAsk | null = null;

  build() {
    if (this.radio !== null && this.ask !== null) {
      Column({ space: 10 }) {
        Row() {
          Column({ space: 3 }) {
            Text(Words.composer.whoFor).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink)
            Text('“' + this.ask.text + '”').fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet).maxLines(2)
          }
          .layoutWeight(1)
          .alignItems(HorizontalAlign.Start)
          Stack() {
            RoundIcon($r('app.media.ic_close'), 32, 14, Palette.ink)
          }
          .onClick(() => this.radio!.choose(null))
        }
        .width('100%')
        .alignItems(VerticalAlign.Top)
        Scroll() {
          Row({ space: 8 }) {
            if (this.ask.all > 1) {
              Text(Words.feed.send + ' · ' + this.ask.all.toString())
                .fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .height(44).padding({ left: 12, right: 12 }).backgroundColor(Palette.raised).borderRadius(22)
                .onClick(() => this.radio!.chooseAll())
            }
            ForEach(this.ask.choices, (c: DeskChoice) => {
              Row({ space: 7 }) {
                AgentBadge({ text: c.badge, colour: c.colour, side: 20 })
                Text(c.callsign).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
              }
              .height(44)
              .padding({ left: 12, right: 12 })
              .backgroundColor(Palette.raised)
              .borderRadius(22)
              .onClick(() => this.radio!.choose(c.id))
            }, (c: DeskChoice) => c.id)
          }
        }
        .scrollable(ScrollDirection.Horizontal)
        .scrollBar(BarState.Off)
        .width('100%')
        .align(Alignment.Start)
      }
      .width('100%')
      .padding(14)
      .backgroundColor(Palette.card)
      .borderRadius(22)
      .border({ width: 1, color: alpha(Palette.ask, 0.5), radius: 22 })
    }
  }
}

/** The room the line takes, whether anyone is at work or not, so the chat above it never moves. */
export const WORKING_FOOT_HEIGHT: number = 58;

/** Who is at work, at the foot of the chat, where a chat shows who is typing: their badges, a word, three dots. */
@ComponentV2
export struct WorkingFoot {
  @Param workers: Array<DeskWorker> = [];
  @Local beat: number = 0;

  words(): string {
    let subagents = 0;
    this.workers.forEach((w) => {
      subagents += w.subagents;
    });
    return workingWords(this.workers.map((w) => w.callsign), subagents);
  }

  build() {
    Stack({ alignContent: Alignment.BottomStart }) {
      if (this.workers.length > 0) {
        Row({ space: 10 }) {
          BadgePile({ agents: this.workers })
          Text(this.words()).fontSize(14).fontFamily(Inter.medium).fontColor(Palette.quiet).maxLines(1).flexShrink(1)
          Row({ space: 4 }) {
            ForEach([0, 1, 2], (i: number) => {
              Circle()
                .width(5)
                .height(5)
                .fill(Palette.signal)
                .opacity(0.35 + 0.65 * this.beat)
                .translate({ y: -2 * this.beat })
                .animation({ duration: 600, delay: i * 200, iterations: -1, playMode: PlayMode.Alternate })
            })
          }
          .onAppear(() => {
            this.beat = 1;
          })
        }
        .height(24)
        .padding({ left: 6 })
      }
    }
    .width('100%')
    .height(WORKING_FOOT_HEIGHT)
  }
}
