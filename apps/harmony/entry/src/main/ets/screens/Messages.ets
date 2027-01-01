// One message in the chat, each kind drawn its own way, as Messages.swift and Answers.swift draw them: a report, a
// question, something he said, and something of his that has not gone yet. What a long press offers on each, and
// what comes with a line besides its words (LineParts.ets), are the iPhone's too.
import {
  ChatMessage, ChatWho, DeskOutgoing, DeskTake, DeskAsk, DeskChoice, DeskMember, DeskWorker, DeskWhole_Failed,
  DeskWhole_Loading, LineMark, LineMark_Unjudged, Fold, Stage, AnswerButton, Tapped_YourCall, Tapped_Allow,
  Tapped_Deny, answerButtons, workingWords, markWords, takeOverQuestion, tryingLine, voiceWords, DeskVoiceWords
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Lines } from '../core/Lines';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { AgentBadge, BadgePile, Glyph, LineHead, RoundIcon, Who } from './Marks';
import { Prose, ProseLine } from './Prose';
import { PictureStrip, SentFiles } from './Pictures';
import {
  AccountLink, AgentFiles, CallCard, LineMarks, LinkRow, PlayTake, SecretSendCard, TransferLine, UnsentPictures,
  clock, secretOf, transferOf
} from './LineParts';
import { AnswerApart, apartAgent } from './TakeOver';

const VOICE: DeskVoiceWords = voiceWords();

/**
 * Who said a line, as the small row above it, with a mark for each thing true of it. Between agents on two of his
 * computers: each name opens that agent's own chat (or, unknown here, the conversation), and the arrow between
 * them the conversation. Otherwise a tap shows only that agent, or for a line between agents its conversation.
 */
@ComponentV2
struct Speaker {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;

  end(who: ChatWho): void {
    const r = this.radio!;
    if (who.agent !== null && (r.member(who.agent) !== null || (r.view !== null && r.view.workers.some(w => w.id == who.agent)))) {
      r.look(null, who.agent);
    } else {
      Lines.openThread(r, this.m!);
    }
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      if (this.m.peer !== null && this.m.reader !== null) {
        Row({ space: 6 }) {
          Row() {
            Who({ who: this.m.writer })
          }
          .onClick(() => this.end(this.m!.writer))
          Stack() {
            Glyph($r('app.media.ic_arrow_forward'), 12, Palette.dim)
          }
          .width(24)
          .height(24)
          .accessibilityText(Words.feed.seeConversation)
          .onClick(() => Lines.openThread(this.radio!, this.m!))
          Row() {
            Who({ who: this.m.reader })
          }
          .onClick(() => this.end(this.m!.reader!))
          if (this.m.marks.length > 0) {
            LineMarks({ marks: this.m.marks })
          }
        }
        .alignItems(VerticalAlign.Center)
      } else {
        Row({ space: 7 }) {
          LineHead({ m: this.m })
          if (this.m.marks.length > 0) {
            LineMarks({ marks: this.m.marks })
          }
        }
        .alignItems(VerticalAlign.Center)
        .onClick(() => {
          if (this.m!.peer !== null) {
            Lines.openThread(this.radio!, this.m!);
          } else {
            this.radio!.look(null, this.m!.agent);
          }
        })
      }
    }
  }
}

/**
 * What a long press on something an agent said offers: its words to copy, under why it was not read aloud or not
 * shortened when it carries such a mark, and Delete, which takes it off this phone (his computers keep it).
 */
@Builder
function LineMenu(radio: Radio, m: ChatMessage) {
  Menu() {
    if (m.marks.length > 0) {
      MenuItemGroup({ header: m.marks.map((k: LineMark) => markWords(k)).join(' ') }) {
        MenuItem({ startIcon: $r('app.media.ic_copy'), content: Words.feed.copy })
          .onClick(() => Platform.copy(radio.whole(m)))
      }
    } else {
      MenuItem({ startIcon: $r('app.media.ic_copy'), content: Words.feed.copy })
        .onClick(() => Platform.copy(radio.whole(m)))
    }
    MenuItem({ startIcon: $r('app.media.ic_delete'), content: Words.feed.delete_ })
      .contentFontColor(Palette.red)
      .onClick(() => Lines.deleteLine(radio, m.id))
  }
}

/**
 * Something an agent reported: who, its line, and what came with it. A tap picks it, so what he says next answers
 * it; a line between agents on two of his computers opens their conversation instead. The button beside a long one
 * shows all of it.
 */
@ComponentV2
export struct Report {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  /** How wide the line is: its words are kept to it less the button beside them. */
  @Local wide: number = 0;

  picked(): boolean {
    const r = this.radio;
    return r !== null && r.view !== null && this.m !== null && r.view.composer.picked == this.m.id;
  }

  /**
   * Showing everything it wrote: his own choice for it, else how the core says it starts, else whether he reads
   * everything. A request for leave that is over is worth a glance however long its command: its first lines.
   */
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
    return m.permission ? false : (m.starts == Fold.Open || r.showWhole);
  }

  unshortened(): boolean {
    const m = this.m;
    return m !== null && m.marks.some((k) => k instanceof LineMark_Unjudged) && (m.long || m.text.length > 280);
  }

  /** Cut to its first lines: three for a request for leave, five for anything else. */
  lines(): number {
    const m = this.m!;
    if ((this.unshortened() || (m.long && m.permission)) && !this.whole()) {
      return 5;
    }
    return -1;
  }

  loading(): boolean {
    const r = this.radio;
    if (r === null || r.view === null || this.m === null) {
      return false;
    }
    const w = r.view.whole.get(this.m.id);
    return w !== undefined && w instanceof DeskWhole_Loading;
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

  @Builder
  menu() {
    LineMenu(this.radio!, this.m!)
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Column({ space: 5 }) {
        Speaker({ radio: this.radio, m: this.m })

        Row({ space: 6 }) {
          Column() {
            if (this.m.call !== null) {
              // a call it asked leave to make, answered: the call itself, never its input as JSON
              CallCard({ m: this.m, call: this.m.call })
            } else if (this.whole()) {
              Prose({ text: this.radio.whole(this.m), textSize: 17, colour: Palette.ink })
            } else {
              ProseLine({ text: this.m.text, textSize: 17, colour: Palette.soft, lines: this.lines() })
            }
          }
          .flexShrink(1)
          .constraintSize({ maxWidth: this.wide > 0 && (this.m.long || this.unshortened()) ? this.wide - 36 : '100%' })
          .alignItems(HorizontalAlign.Start)
          .onClick(() => {
            if (this.m!.peer !== null) {
              Lines.openThread(this.radio!, this.m!);
            } else {
              this.radio!.pick(this.picked() ? null : this.m!.id);
            }
          })

          if (this.m.long || this.unshortened()) {
            Stack() {
              // while all of it is on its way, the button says so in its own place
              if (this.whole() && this.loading()) {
                LoadingProgress().width(18).height(18).color(Palette.quiet)
              } else if (this.whole()) {
                Glyph($r('app.media.ic_expand_less'), 18, Palette.quiet)
              } else {
                Glyph($r('app.media.ic_expand_more'), 18, Palette.quiet)
              }
            }
            .width(30)
            .height(30)
            // the words give way to it, never it to them
            .flexShrink(0)
            .borderRadius(15)
            .backgroundColor(Palette.field)
            .accessibilityText(this.whole() ? Words.feed.showShort : Words.feed.showEverything)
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
        // wrapped words never push the button past the edge
        .constraintSize({ maxWidth: '100%' })
        // when he reads everything by default, the whole of it is fetched as the line comes on screen
        .onAppear(() => {
          if (this.whole()) {
            this.radio!.loadFull(this.m!);
          }
        })

        if (this.whole() && this.failed() !== null) {
          Row({ space: 10 }) {
            Text(Words.feed.wholeFailed + ' ' + this.failed()).fontSize(13).fontColor(Palette.ask).fontFamily(Inter.regular)
              .flexShrink(1)
            Text(Words.feed.tryAgain).fontSize(13).fontColor(Palette.ink).fontFamily(Inter.semibold)
              .onClick(() => this.radio!.loadFull(this.m!))
          }
        }

        // the pictures the agent meant him to see, under its words, then its files and links
        if (this.m.pictures.length > 0) {
          PictureStrip({ radio: this.radio, m: this.m, tall: 150 })
        }
        if (this.m.files.length > 0) {
          AgentFiles({ radio: this.radio, m: this.m, view: this.radio.view })
        }
        if (this.m.links.length > 0) {
          LinkRow({ radio: this.radio, m: this.m })
        }
        // files that went between agents, and the way to his accounts from a failure that is the account's
        if (transferOf(this.radio, this.m) !== null) {
          TransferLine({ t: transferOf(this.radio, this.m) })
        }
        AccountLink({ radio: this.radio, m: this.m })
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 6, right: 6, top: this.picked() ? 8 : 0, bottom: this.picked() ? 8 : 0 })
      .backgroundColor(this.picked() ? Palette.card : Color.Transparent)
      .borderRadius(16)
      .onAreaChange((_old: Area, now: Area) => {
        this.wide = (now.width as number) - 12;
      })
      .bindContextMenu(this.menu(), ResponseType.LongPress)
    }
  }
}

/** A request for leave whose command is taller than this is drawn cut to it until he opens it. */
const LEAVE_CAP: number = 200;

/**
 * A question. While it is open it has an amber edge and its answers as buttons; once answered it folds down to the
 * question alone. A tap on the sentence picks it: what he says or types next is its answer. The button in the corner
 * opens everything behind it, as a tap on one already answered does.
 */
@ComponentV2
export struct Question {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  /** Its words are taller than a request for leave is drawn; it stays so once seen so. */
  @Local tall: boolean = false;
  @Local opened: boolean = false;

  picked(): boolean {
    const r = this.radio;
    return r !== null && r.view !== null && this.m !== null && r.view.composer.picked == this.m.id;
  }

  /** A long command, cut until he opens it, with the way to see the rest. */
  folding(): boolean {
    const m = this.m!;
    return m.permission && m.open && this.tall && m.call === null;
  }

  capped(): boolean {
    return this.folding() && !this.opened;
  }

  /** A request for leave, or any long question, already answered is worth a glance: three lines. */
  settled(): boolean {
    const m = this.m!;
    return m.starts == Fold.Folded && (m.permission || this.tall);
  }

  @Builder
  menu() {
    LineMenu(this.radio!, this.m!)
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Stack({ alignContent: Alignment.TopEnd }) {
        Column({ space: this.m.open ? 12 : 6 }) {
          Speaker({ radio: this.radio, m: this.m })

          Stack({ alignContent: Alignment.Bottom }) {
            Column() {
              if (this.m.call !== null) {
                // a call it asks leave to make: the call itself, never its input as JSON
                CallCard({
                  m: this.m, call: this.m.call, textSize: this.m.open ? 18 : 16,
                  base: this.m.open ? Inter.semibold : Inter.regular, colour: this.m.open ? Palette.ink : Palette.soft,
                  saidInset: this.m.open ? 72 : 0
                })
              } else {
                ProseLine({
                  text: this.m.text,
                  textSize: this.m.open ? 18 : 16,
                  colour: this.m.open ? Palette.ink : Palette.soft,
                  base: this.m.open ? Inter.semibold : Inter.regular,
                  lines: this.settled() ? 3 : -1
                })
              }
            }
            .width('100%')
            .alignItems(HorizontalAlign.Start)
            .padding({ right: this.m.open && this.m.call === null ? 72 : 0 })
            .onAreaChange((_: Area, now: Area) => {
              const long = (now.height as number) > LEAVE_CAP + 40;
              // cut, it measures short: it stays long once seen so
              if (long) {
                this.tall = true;
              } else if (this.m!.open && !this.capped()) {
                this.tall = false;
              }
            })
            // cut: it fades out at the foot, so nothing is hidden unsaid
            if (this.capped()) {
              Column()
                .width('100%')
                .height(56)
                .hitTestBehavior(HitTestMode.None)
                .linearGradient({
                  direction: GradientDirection.Bottom,
                  colors: [[alpha(Palette.card, 0), 0], [Palette.card, 1]]
                })
            }
          }
          .width('100%')
          .constraintSize({ maxHeight: this.capped() ? LEAVE_CAP : 100000 })
          .clip(true)
          .onClick(() => {
            // a long command opens and closes under his finger; Allow and Deny are buttons of their own below
            if (this.folding()) {
              this.opened = !this.opened;
            } else if (this.m!.open) {
              this.radio!.pick(this.picked() ? null : this.m!.id);
            } else {
              Lines.get().showContext(this.m);
            }
          })

          if (this.folding()) {
            Row({ space: 6 }) {
              if (this.opened) {
                Glyph($r('app.media.ic_expand_less'), 16, Palette.soft)
              } else {
                Glyph($r('app.media.ic_expand_more'), 16, Palette.soft)
              }
              Text(this.opened ? Words.desk.showLess : Words.desk.showAll).fontSize(13).fontFamily(Inter.semibold)
                .fontColor(Palette.soft)
            }
            .height(32)
            .onClick(() => {
              this.opened = !this.opened;
            })
          }
          if (this.m.pictures.length > 0) {
            PictureStrip({ radio: this.radio, m: this.m, tall: this.m.open ? 150 : 96 })
          }
          if (this.m.files.length > 0) {
            AgentFiles({ radio: this.radio, m: this.m, view: this.radio.view })
          }
          if (this.m.links.length > 0) {
            LinkRow({ radio: this.radio, m: this.m })
          }
          // a request to send secret files: what it would send, from whom, to whom and why, above Allow and Deny
          if (this.m.open && secretOf(this.radio, this.m) !== null) {
            SecretSendCard({ s: secretOf(this.radio, this.m) })
          }
          AccountLink({ radio: this.radio, m: this.m })
          if (this.m.open) {
            Answers({ radio: this.radio, m: this.m })
          }
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding({ left: 16, right: 16, top: 14, bottom: this.m.open ? 14 : 12 })

        if (this.m.open) {
          // more about it, and to its right the way to let it go unanswered, each with its own place to tap
          Row({ space: 6 }) {
            Stack() {
              RoundIcon($r('app.media.ic_info'), 28, 13, Palette.soft)
            }
            .width(38)
            .height(44)
            .accessibilityText(Words.feed.aboutQuestion)
            .onClick(() => Lines.get().showContext(this.m))
            Stack() {
              RoundIcon($r('app.media.ic_close'), 28, 13, Palette.soft)
            }
            .width(38)
            .height(44)
            .accessibilityText(Words.feed.ignoreQuestion)
            .onClick(() => this.radio!.dismiss(this.m!))
          }
          .margin({ right: 4 })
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
      .bindContextMenu(this.menu(), ResponseType.LongPress)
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
  /** Told once he has answered, or gone to answer in his own words: the context page closes on it. */
  @Event after: () => void = () => {};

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
    this.after();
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
      this.after();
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
      this.after();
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
                  this.after();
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
      return Words.desk.readAt + ' ' + clock(d.readAt);
    }
    return Words.desk.delivered;
  }

  read(): boolean {
    const r = this.radio;
    return r !== null && r.view !== null && r.view.latest !== null && r.view.latest.readAt !== null;
  }

  /** One upright picture (a screenshot) stands to the left of his words, so it costs no height of its own. */
  beside(): boolean {
    const m = this.m!;
    return m.pictures.length == 1 && m.pictures[0].height > m.pictures[0].width;
  }

  /** Hold it: copy it, send the same words to someone else, or delete it from this phone. */
  @Builder
  menu() {
    Menu() {
      MenuItem({ startIcon: $r('app.media.ic_copy'), content: Words.feed.copy })
        .onClick(() => Platform.copy(this.radio!.whole(this.m!)))
      MenuItem({
        startIcon: $r('app.media.ic_forward'), content: Words.feed.sendToSomeoneElse,
        endIcon: $r('app.media.ic_chevron_right'), builder: (): void => this.agentsMenu()
      })
      MenuItem({ startIcon: $r('app.media.ic_delete'), content: Words.feed.delete_ })
        .contentFontColor(Palette.red)
        .onClick(() => Lines.deleteLine(this.radio!, this.m!.id))
    }
  }

  @Builder
  agentsMenu() {
    Menu() {
      ForEach(Lines.agents(this.radio!), (a: DeskMember) => {
        MenuItem({ content: a.callsign })
          .onClick(() => Lines.resend(this.radio!, this.m!, a))
      }, (a: DeskMember) => a.id)
    }
  }

  @Builder
  words() {
    Column() {
      Text(this.open ? this.radio!.whole(this.m!) : this.m!.text)
        .fontSize(16)
        .fontFamily(Inter.medium)
        .fontColor(Palette.ground)
        .maxLines(this.open ? 100000 : 5)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      if (this.m!.long) {
        Glyph(this.open ? $r('app.media.ic_expand_less') : $r('app.media.ic_expand_more'), 16, alpha(Palette.ground, 0.45))
      }
    }
    .alignItems(HorizontalAlign.End)
    .padding({ left: 14, right: 14, top: 9, bottom: 9 })
    .backgroundColor(Palette.ink)
    .borderRadius({ topLeft: 18, bottomLeft: 18, bottomRight: 6, topRight: 18 })
    .opacity(this.m!.queued || this.m!.heldThere ? 0.6 : 1)
    .onClick(() => {
      if (!this.open && this.m!.long) {
        this.radio!.loadFull(this.m!);
      }
      this.open = !this.open;
    })
    .bindContextMenu(this.menu(), ResponseType.LongPress)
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
        // one upright picture to the left of his words; anything else he attached sits over them, its right edge
        // on theirs
        Row({ space: 8 }) {
          if (this.beside()) {
            PictureStrip({ radio: this.radio, m: this.m, tall: 104 })
          }
          Column({ space: 6 }) {
            if (this.m.pictures.length > 0 && !this.beside()) {
              PictureStrip({ radio: this.radio, m: this.m, tall: 120 })
            }
            if (this.m.files.length > 0) {
              SentFiles({ files: this.m.files })
            }
            if (this.m.text.length > 0 || (this.m.pictures.length == 0 && this.m.files.length == 0)) {
              this.words()
            }
          }
          .alignItems(HorizontalAlign.End)
          .flexShrink(1)
        }
        .alignItems(VerticalAlign.Top)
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

/**
 * Something he sent that is on its way or was not delivered. Once it has been trying for a while it says since when
 * and how the last try went, and can be given up on. One not delivered says why, in the core's line, and stays: to
 * play, delete, copy, try again or pick who it is for, and to take over the agent it did not reach when the core
 * says that can be done.
 */
@ComponentV2
export struct Unsent {
  @Param radio: Radio | null = null;
  @Param o: DeskOutgoing | null = null;
  @Local open: boolean = false;

  /** As the desk has it now: the chat draws its row again only when what it is keyed by changes. */
  now(): DeskOutgoing {
    const v = this.radio!.view;
    if (v !== null) {
      const found = v.sending.find((s) => s.id == this.o!.id);
      if (found !== undefined) {
        return found;
      }
    }
    return this.o!;
  }

  /** The agent it did not reach, when the core says taking it over would let it go. */
  takeOverAgent(): DeskMember | null {
    const id = this.now().takeOver;
    if (id === null) {
      return null;
    }
    const got = this.radio!.member(id);
    return got === null ? null : got.agent;
  }

  tryingLine(): string {
    const o = this.now();
    return tryingLine(o.tryingSince === null ? null : clock(o.tryingSince), o.trying ?? '');
  }

  askTakeOver(agent: DeskMember): void {
    AlertDialog.show({
      title: takeOverQuestion(agent.callsign),
      message: Words.feed.takeOverSendLine,
      backgroundColor: Palette.card,
      primaryButton: { value: Words.feed.cancel, fontColor: Palette.soft, action: () => {} },
      secondaryButton: {
        value: Words.feed.takeOverAndSend, fontColor: Palette.ink,
        action: () => Lines.takeOverAndSend(this.radio!, this.now())
      }
    });
  }

  build() {
    if (this.radio !== null && this.o !== null) {
      Column({ space: 5 }) {
        // what he sent with it, as the phone has it
        if (this.now().pictures.length > 0) {
          UnsentPictures({ pictures: this.now().pictures, faded: this.now().notDelivered !== null })
        }
        if (this.now().files.length > 0) {
          SentFiles({ files: this.now().files })
        }
        Text(this.now().shown)
          .fontSize(16)
          .fontFamily(Inter.medium)
          .fontColor(Palette.ground)
          .maxLines(this.open ? 100000 : 5)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .padding({ left: 14, right: 14, top: 9, bottom: 9 })
          .backgroundColor(alpha(Palette.ink, this.now().notDelivered === null ? 0.45 : 0.3))
          .borderRadius(18)
          .onClick(() => {
            this.open = !this.open;
          })
        if (this.now().notDelivered !== null) {
          Text(this.now().notDelivered).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.ask).textAlign(TextAlign.End)
          Row({ space: 18 }) {
            if (this.now().recording) {
              PlayTake({ radio: this.radio, take: this.now().id })
            }
            Text(Words.composer.delete_).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.quiet)
              .onClick(() => Lines.get().discardUnsent(this.radio!, this.now()))
            Text(Words.composer.copy).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.quiet)
              .onClick(() => Platform.copy(this.now().text))
            if (this.now().pick) {
              Text(Words.composer.pickAgent).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .onClick(() => Lines.pickFor(this.radio!, this.now()))
            } else {
              Text(Words.composer.tryAgain).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .onClick(() => this.radio!.sendAgain(this.now()))
            }
          }
          .alignItems(VerticalAlign.Center)
          if (this.takeOverAgent() !== null) {
            Text(Words.composer.takeOverAndSend).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
              .onClick(() => this.askTakeOver(this.takeOverAgent()!))
          }
        } else if (this.now().stage == Stage.Left) {
          Text(Words.composer.waitingForComputer).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet)
        } else if (this.now().trying !== null) {
          Text(this.tryingLine()).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet).textAlign(TextAlign.End)
          // one that has been tried for a while can be given up on: it stops being tried and leaves the chat
          Text(Words.composer.delete_).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.quiet)
            .onClick(() => Lines.get().discardUnsent(this.radio!, this.now()))
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.End)
    }
  }
}

/**
 * Something he said aloud that was not heard, or was heard and not sent: one line from the core, and what he can
 * do with it. The recording is kept until it goes or he lets it go; he can always let it go, even while it is being
 * heard again.
 */
@ComponentV2
export struct TakeBanner {
  @Param radio: Radio | null = null;
  @Param take: DeskTake | null = null;

  build() {
    if (this.radio !== null && this.take !== null) {
      Column({ space: 5 }) {
        Text(this.take.line).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.ask).textAlign(TextAlign.End)
        Row({ space: 18 }) {
          PlayTake({ radio: this.radio, take: this.take.id })
          Text(VOICE.discard).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.quiet)
            .onClick(() => Lines.get().discardTake(this.radio!, this.take!.id))
          if (!this.take.busy) {
            Text(VOICE.tryAgain).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
              .onClick(() => this.radio!.takeAgain(this.take!.id))
          }
        }
        .alignItems(VerticalAlign.Center)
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
