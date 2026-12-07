// What goes with a line in the chat besides its words, as the iPhone draws it: the files an agent sent (AttachTray.swift's
// AgentFiles), its links (Pictures.swift's LinkRow), a call it asks leave to make (CallCard.swift), files that went
// between agents and a request to send secret ones, the way to his accounts (PeerFiles.swift), the marks beside a
// line, and the button that plays a recording of his. Every word on them is the core's.
import {
  ChatCall, ChatCallRow, ChatFile, ChatLink, ChatMessage, DeskSecretFile, DeskRow, DeskSecretSend, DeskTransfer,
  DeskTransferFile, DeskView, DeskVideo, DeskVideo_Failed, DeskVideo_Here, DeskVideo_Loading, FileKind, LineMark,
  LineMark_NotRead, ChatPicture, accountFix, AccountFix, markWords, NoteLevel
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Lines } from '../core/Lines';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { Glyph, Who } from './Marks';
import { ProseLine } from './Prose';

/** A file's size, as people say it. */
export function sizeWords(bytes: number): string {
  if (bytes < 1000) {
    return bytes + ' bytes';
  }
  if (bytes < 1000000) {
    return Math.floor(bytes / 1000) + ' KB';
  }
  if (bytes < 1000000000) {
    return (bytes / 1000000).toFixed(1) + ' MB';
  }
  return (bytes / 1000000000).toFixed(1) + ' GB';
}

/** A time of day as the phone's clock says it, from milliseconds since 1970. */
export function clock(ms: number): string {
  const at = new Date(ms);
  const mm = at.getMinutes();
  return at.getHours().toString() + ':' + (mm < 10 ? '0' : '') + mm.toString();
}

/** What is true of a line beside its words, each a small mark: as the agent wrote it, or not read aloud. */
@ComponentV2
export struct LineMarks {
  @Param marks: Array<LineMark> = [];

  build() {
    Row({ space: 4 }) {
      ForEach(this.marks, (k: LineMark) => {
        if (k instanceof LineMark_NotRead) {
          Glyph($r('app.media.ic_volume_off'), 13, Palette.dim)
        } else {
          Glyph($r('app.media.ic_text_off'), 13, Palette.dim)
        }
      }, (k: LineMark, i: number) => i + '/' + markWords(k))
    }
    .accessibilityText(this.marks.map((k) => markWords(k)).join(' '))
  }
}

/** Play the recording of something he said; tapped again, stop. */
@ComponentV2
export struct PlayTake {
  @Param radio: Radio | null = null;
  @Param take: string = '';

  build() {
    Stack() {
      if (Lines.get().playingTake == this.take) {
        Glyph($r('app.media.ic_stop'), 18, Palette.ink)
      } else {
        Glyph($r('app.media.ic_play'), 18, Palette.ink)
      }
    }
    .width(28)
    .height(28)
    .accessibilityText(Lines.get().playingTake == this.take ? Words.composer.pause : Words.composer.play)
    .onClick(() => Lines.get().playTake(this.radio!, this.take))
  }
}

/** The pictures he sent with something not delivered: small, from the phone's own copy. */
@ComponentV2
export struct UnsentPictures {
  @Param pictures: Array<ChatPicture> = [];
  @Param faded: boolean = false;

  build() {
    Row({ space: 6 }) {
      ForEach(this.pictures, (p: ChatPicture) => {
        Stack() {
          if (p.onPhone !== null) {
            Image('file://' + p.onPhone).width(64).height(64).objectFit(ImageFit.Cover)
          }
        }
        .width(64)
        .height(64)
        .borderRadius(12)
        .clip(true)
        .backgroundColor(Palette.raised)
      }, (p: ChatPicture) => p.id + (p.onPhone ?? ''))
    }
    .opacity(this.faded ? 0.6 : 1)
    .accessibilityText(this.pictures.length == 1 ? Words.feed.picture : this.pictures.length + ' pictures')
  }
}

/** How far a file he tapped has come, as a key: a row is drawn again only when it changes. */
function fetchKey(d: DeskVideo | undefined): string {
  if (d === undefined) {
    return '';
  }
  if (d instanceof DeskVideo_Loading) {
    return 'l' + Math.round((d as DeskVideo_Loading).got * 50);
  }
  if (d instanceof DeskVideo_Failed) {
    return 'f' + (d as DeskVideo_Failed).why;
  }
  return 'h';
}

/**
 * The files an agent sent him that have no picture (a PDF, a zip, a log), each a chip by its name and size. A tap
 * fetches it from his computer, with a ring while it comes, and opens it on the phone; once fetched it opens at once.
 */
@ComponentV2
export struct AgentFiles {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  /** The desk's view, handed down so a file he tapped is opened as soon as it has come. */
  @Param view: DeskView | null = null;
  /** The file he tapped, while it is fetched: opened once the core has it on the phone. */
  @Local opening: string | null = null;

  fetching(f: ChatFile): DeskVideo | undefined {
    const v = this.view;
    if (v === null || f.id === null) {
      return undefined;
    }
    return v.files.get(f.id);
  }

  @Monitor('view')
  came(): void {
    const id = this.opening;
    const v = this.view;
    if (id === null || v === null) {
      return;
    }
    const got = v.files.get(id);
    if (got !== undefined && got instanceof DeskVideo_Here) {
      this.opening = null;
      Lines.show(this.radio!, (got as DeskVideo_Here).path);
    } else if (got !== undefined && got instanceof DeskVideo_Failed) {
      this.opening = null;
    }
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Column({ space: 6 }) {
        ForEach(this.m.files, (f: ChatFile) => {
          Row({ space: 10 }) {
            Stack() {
              Glyph($r('app.media.ic_file'), 22, Palette.soft)
              if (this.fetching(f) instanceof DeskVideo_Loading) {
                Progress({ value: Math.max(4, (this.fetching(f) as DeskVideo_Loading).got * 100), total: 100, type: ProgressType.Ring })
                  .width(24).height(24).color(Palette.ink).style({ strokeWidth: 2.5 })
              }
            }
            .width(26)
            Column({ space: 2 }) {
              Text(f.name).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
                .textOverflow({ overflow: TextOverflow.Ellipsis })
              Text(sizeWords(f.bytes)).fontSize(13).fontFamily(Inter.medium).fontColor(alpha(Palette.ink, 0.6)).maxLines(1)
              if (this.fetching(f) instanceof DeskVideo_Failed) {
                Text((this.fetching(f) as DeskVideo_Failed).why).fontSize(13).fontFamily(Inter.regular)
                  .fontColor(Palette.ask).maxLines(2)
              }
            }
            .alignItems(HorizontalAlign.Start)
            .flexShrink(1)
          }
          .constraintSize({ maxWidth: 260, minHeight: 56 })
          .padding({ left: 12, right: 16, top: 8, bottom: 8 })
          .borderRadius(14)
          .backgroundColor(Palette.raised)
          .border({ width: 1, color: alpha('#FFFFFF', 0.08), radius: 14 })
          .opacity(f.id === null ? 0.6 : 1)
          .accessibilityText(Words.feed.file + ', ' + f.name + ', ' + sizeWords(f.bytes))
          .onClick(() => {
            if (Lines.openFile(this.radio!, this.m!, f)) {
              this.opening = f.id;
            }
          })
        }, (f: ChatFile, i: number) => i + '/' + f.name + '/' + fetchKey(this.fetching(f)))
      }
      .alignItems(HorizontalAlign.Start)
    }
  }
}

/** The mark for a kind of link, by the name the catalogue gives it in Apple's set. */
@Builder
function LinkMark(symbol: string) {
  Stack() {
    Glyph($r('app.media.ic_link'), 17, Palette.soft)
  }
  .width(32)
  .height(32)
  .borderRadius(9)
  .backgroundColor(Palette.field)
}

/**
 * The web addresses that go with a message. One whose maker's tool said what it is (a pull request, a published
 * page) is a card: what it is called and what kind of thing it is. Any other is a small button called by the site
 * it goes to. A tap opens the address, in the app that owns such addresses when there is one.
 */
@ComponentV2
export struct LinkRow {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;

  made(): Array<ChatLink> {
    return this.m === null ? [] : this.m.links.filter((l) => l.kind.length > 0 || l.title.length > 0);
  }

  plain(): Array<ChatLink> {
    return this.m === null ? [] : this.m.links.filter((l) => l.kind.length == 0 && l.title.length == 0);
  }

  open(l: ChatLink): void {
    Platform.open(this.radio!.abilityContext(), l.address);
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      Column({ space: 8 }) {
        ForEach(this.made(), (l: ChatLink) => {
          Row({ space: 11 }) {
            if (l.symbol_.length > 0) {
              LinkMark(l.symbol_)
            }
            Column({ space: 2 }) {
              Text(l.title.length > 0 ? l.title : l.host).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis })
              if (l.kind.length > 0) {
                Text(l.kind).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet).maxLines(1)
              }
            }
            .alignItems(HorizontalAlign.Start)
            .layoutWeight(1)
            Glyph($r('app.media.ic_north_east'), 14, Palette.quiet)
          }
          .width('100%')
          .constraintSize({ minHeight: 44 })
          .padding({ left: 12, right: 12, top: 9, bottom: 9 })
          .borderRadius(14)
          .backgroundColor(Palette.raised)
          .onClick(() => this.open(l))
        }, (l: ChatLink) => l.address)
        if (this.plain().length > 0) {
          Scroll() {
            Row({ space: 8 }) {
              ForEach(this.plain(), (l: ChatLink) => {
                Row({ space: 6 }) {
                  Text(l.host.length > 0 ? l.host : 'Link').fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink)
                    .maxLines(1)
                  Glyph($r('app.media.ic_north_east'), 13, Palette.ink)
                }
                .height(44)
                .padding({ left: 14, right: 14 })
                .borderRadius(22)
                .backgroundColor(Palette.raised)
                .onClick(() => this.open(l))
              }, (l: ChatLink) => l.address)
            }
          }
          .scrollable(ScrollDirection.Horizontal)
          .scrollBar(BarState.Off)
          .align(Alignment.Start)
          .width('100%')
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
    }
  }
}

/**
 * A call an agent asks leave to make, drawn as the call itself and never as its input in JSON: what the line says,
 * then the call in a panel of its own. A message to another agent: its writer, an arrow and the agent it is written
 * to, then the words. Files sent to him: each by its name. Another of airband's own tools: its sentence. Any other
 * tool: its title over its arguments, folded past a few with the way to see them all.
 */
@ComponentV2
export struct CallCard {
  @Param m: ChatMessage | null = null;
  @Param call: ChatCall | null = null;
  @Param textSize: number = 16;
  @Param base: string = Inter.regular;
  @Param colour: string = Palette.soft;
  /** Room kept at the right of what the line says, for the buttons in an open card's corner. */
  @Param saidInset: number = 0;
  @Local allRows: boolean = false;

  shownRows(): Array<ChatCallRow> {
    const c = this.call!;
    return this.allRows ? c.rows : c.rows.slice(0, Math.min(c.rows.length, c.folded));
  }

  build() {
    if (this.m !== null && this.call !== null) {
      Column({ space: 10 }) {
        Row() {
          ProseLine({ text: this.call.said, textSize: this.textSize, colour: this.colour, base: this.base })
        }
        .width('100%')
        .padding({ right: this.saidInset })
        Column({ space: 8 }) {
          if (this.call.reader !== null) {
            Row({ space: 6 }) {
              Who({ who: this.m.writer, textSize: 13, badge: 18 })
              Glyph($r('app.media.ic_arrow_forward'), 12, Palette.dim)
              Who({ who: this.call.reader, textSize: 13, badge: 18 })
            }
          } else if (this.call.files.length > 0) {
            Column({ space: 6 }) {
              ForEach(this.call.files, (name: string) => {
                Row({ space: 6 }) {
                  Glyph($r('app.media.ic_file'), 15, Palette.soft)
                  Text(name).fontSize(14).fontFamily(Inter.medium).fontColor(Palette.soft).maxLines(1)
                    .textOverflow({ overflow: TextOverflow.Ellipsis }).flexShrink(1)
                }
                .constraintSize({ minHeight: 34 })
                .padding({ left: 10, right: 10 })
                .borderRadius(10)
                .backgroundColor(Palette.field)
              }, (name: string, i: number) => i + '/' + name)
            }
            .alignItems(HorizontalAlign.Start)
          } else if (this.call.sentence !== null) {
            ProseLine({ text: this.call.sentence, textSize: 15, colour: Palette.ink, base: Inter.medium })
          } else {
            Text(this.call.title).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.quiet).maxLines(1)
          }
          if (this.call.text !== null && this.call.text.length > 0) {
            ProseLine({ text: this.call.text, textSize: 15, colour: Palette.ink })
          }
          if (this.call.rows.length > 0) {
            Column({ space: 6 }) {
              ForEach(this.shownRows(), (row: ChatCallRow) => {
                Column({ space: 1 }) {
                  Text(row.key).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.quiet)
                  Text(row.cut ? row.value + '…' : row.value).fontSize(14).fontFamily(Inter.regular)
                    .fontColor(Palette.ink).maxLines(row.cut ? 1 : 3).textOverflow({ overflow: TextOverflow.Ellipsis })
                }
                .alignItems(HorizontalAlign.Start)
              }, (row: ChatCallRow, i: number) => i + '/' + row.key)
              if (this.call.rows.length > this.call.folded) {
                Row({ space: 6 }) {
                  if (this.allRows) {
                    Glyph($r('app.media.ic_expand_less'), 16, Palette.soft)
                  } else {
                    Glyph($r('app.media.ic_expand_more'), 16, Palette.soft)
                  }
                  Text(this.allRows ? Words.desk.showLess : Words.desk.showAll).fontSize(13).fontFamily(Inter.semibold)
                    .fontColor(Palette.soft)
                }
                .height(32)
                .onClick(() => {
                  this.allRows = !this.allRows;
                })
              }
            }
            .alignItems(HorizontalAlign.Start)
          }
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding(12)
        .borderRadius(14)
        .backgroundColor(alpha(Palette.raised, 0.6))
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
    }
  }
}

/** Under a line between agents: who sent what to whom, and each file, or of a secret transfer only the mark. */
@ComponentV2
export struct TransferLine {
  @Param t: DeskTransfer | null = null;

  build() {
    if (this.t !== null) {
      Column({ space: 6 }) {
        Row({ space: 6 }) {
          if (this.t.answer) {
            Glyph($r('app.media.ic_reply'), 13, Palette.quiet)
          } else {
            Glyph($r('app.media.ic_send'), 13, Palette.quiet)
          }
          Text(this.t.line).fontSize(13).fontFamily(Inter.regular).fontColor(alpha(Palette.soft, 0.85)).flexShrink(1)
        }
        .alignItems(VerticalAlign.Top)
        if (this.t.secret) {
          Row({ space: 5 }) {
            Glyph($r('app.media.ic_lock'), 11, Palette.ask)
            Text(this.t.mark).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.ask)
          }
          .padding({ left: 8, right: 8, top: 3, bottom: 3 })
          .borderRadius(8)
          .backgroundColor(alpha(Palette.ask, 0.14))
        } else {
          ForEach(this.t.files, (f: DeskTransferFile) => {
            Row({ space: 10 }) {
              Stack() {
                if (f.kind == FileKind.Picture) {
                  Glyph($r('app.media.ic_photo'), 18, Palette.soft)
                } else if (f.kind == FileKind.Video) {
                  Glyph($r('app.media.ic_movie'), 18, Palette.soft)
                } else {
                  Glyph($r('app.media.ic_file'), 18, Palette.soft)
                }
              }
              .width(22)
              Column({ space: 1 }) {
                Text(f.name).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
                Text(f.size).fontSize(12).fontFamily(Inter.regular).fontColor(alpha(Palette.ink, 0.6))
              }
              .alignItems(HorizontalAlign.Start)
              .flexShrink(1)
            }
            .constraintSize({ maxWidth: 300, minHeight: 48 })
            .padding({ left: 12, right: 12, top: 7, bottom: 7 })
            .borderRadius(14)
            .backgroundColor(Palette.raised)
            .accessibilityText(f.spoken)
          }, (f: DeskTransferFile, i: number) => i + '/' + f.name)
        }
      }
      .alignItems(HorizontalAlign.Start)
      .padding({ top: 2 })
    }
  }
}

/** On a request for leave that would send secret files: what it sends, from whom, to whom and why, and when it is over. */
@ComponentV2
export struct SecretSendCard {
  @Param s: DeskSecretSend | null = null;

  build() {
    if (this.s !== null) {
      Column({ space: 10 }) {
        Row({ space: 8 }) {
          Glyph($r('app.media.ic_lock'), 15, Palette.ask)
          Text(this.s.title).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ask)
        }
        // each file: only this card names them, so he knows what he allows
        ForEach(this.s.files, (f: DeskSecretFile) => {
          Row({ space: 10 }) {
            Column({ space: 1 }) {
              Text(f.name).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
                .textOverflow({ overflow: TextOverflow.Ellipsis })
              Text(f.size).fontSize(12).fontFamily(Inter.regular).fontColor(alpha(Palette.ink, 0.6))
            }
            .alignItems(HorizontalAlign.Start)
            .layoutWeight(1)
            // read character by character, so set in a typeface that keeps them apart
            Text(f.fingerprint).fontSize(12).fontFamily('monospace').fontColor(Palette.soft)
          }
          .width('100%')
          .padding({ left: 10, right: 10, top: 6, bottom: 6 })
          .borderRadius(10)
          .backgroundColor(Palette.raised)
          .accessibilityText(f.spoken)
        }, (f: DeskSecretFile, i: number) => i + '/' + f.name)
        Column({ space: 6 }) {
          ForEach(this.s.rows, (r: DeskRow) => {
            Row({ space: 14 }) {
              Text(r.label).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet).width(64)
              Text(r.value).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.ink).layoutWeight(1)
            }
            .width('100%')
            .alignItems(VerticalAlign.Top)
          }, (r: DeskRow, i: number) => i + '/' + r.label)
        }
        Text(this.s.note + ' ' + this.s.overAt + ' ' + clock(this.s.expires) + '.').fontSize(13).fontFamily(Inter.regular)
          .fontColor(alpha(Palette.soft, 0.85))
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 14, right: 14, top: 12, bottom: 12 })
      .borderRadius(16)
      .backgroundColor(alpha(Palette.ask, 0.06))
      .border({ width: 1, color: alpha(Palette.ask, 0.35), radius: 16 })
    }
  }
}

/**
 * Under a line that tells him of a failure that is the account's: the way to his accounts on the computer it came
 * from, since switching to another account is what fixes it.
 */
@ComponentV2
export struct AccountLink {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;

  fix(): AccountFix | null {
    return this.m === null || this.m.account === null ? null : accountFix(this.m.account);
  }

  build() {
    if (this.radio !== null && this.fix() !== null) {
      Row({ space: 6 }) {
        Glyph($r('app.media.ic_account'), 16, Palette.signal)
        Text(this.fix()!.label).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.signal)
      }
      .height(32)
      .accessibilityDescription(this.fix()!.help)
      // this app has no accounts page yet: what to do is said instead
      .onClick(() => this.radio!.tell(this.fix()!.help, NoteLevel.Warning))
    }
  }
}

/** The transfer a line between agents carried, when it is one: the core's record of it. */
export function transferOf(radio: Radio, m: ChatMessage): DeskTransfer | null {
  return m.peer !== null ? radio.desk.transfer(m.id) : null;
}

/** The card for a secret transfer this request for leave is, when it is one. */
export function secretOf(radio: Radio, m: ChatMessage): DeskSecretSend | null {
  return m.permission ? radio.desk.secretSend(m.id) : null;
}
