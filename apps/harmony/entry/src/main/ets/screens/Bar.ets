// The bottom of the chat (FeedView+Bar.swift): what he is told, who he is answering, and the buttons. Talk is the
// big one; beside it reading aloud, the keyboard, and + for the commands. What each does is the core's.
import {
  AgentState, DeskMenuItem_Stop, CommandOffer, CommandsView, DeskView, MentionOffer, MentionsView, MicState, NoteLevel, Readying, RadioStatus_Listening,
  RadioStatus_Sending, RadioStatus_Speaking, labelWords, ButtonWords, DeskCommandRow, DeskMember, DeskTakeOver_Taking,
  takingOverLine, takeOverTitle, voiceWords, micExample, DeskVoiceWords
} from '../core/airband_radio';
import { Radio, Notice, NoticeAction } from '../core/Radio';
import { Hints } from '../core/Hints';
import { CommandPileList } from './CommandPile';
import { CaptionLine } from './Talking';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { AgentBadge, Glyph, frosted } from './Marks';
import { AskCard } from './Messages';
import { AttachButton, AttachTiles, Tray } from './Tray';
import { PasteOffer, PastedChip } from './Paste';
import { NoWayIn } from './TakeOver';

/** What the talking and listening lines say: the core's. */
const VOICE: DeskVoiceWords = voiceWords();

/** What he sent from the box, as its button shows it: nothing (the microphone again), on its way (a small
 * spinner), there (a tick for a moment), or not sent (try again). */
enum BoxSend {
  None = 0,
  Going = 1,
  There = 2,
  Failed = 3
}

function noticeColour(n: Notice): string {
  if (n.level == NoteLevel.Error) {
    return Palette.red;
  }
  if (n.level == NoteLevel.Warning) {
    return Palette.orange;
  }
  return Palette.soft;
}

/** How far the listening model he chose has got: a ring around the microphone, the step it is on ahead of what is done. */
@ComponentV2
export struct MicRing {
  @Param readying: Readying | null = null;
  @Param side: number = 102;
  @Param stroke: number = 5;

  build() {
    if (this.readying !== null) {
      Stack() {
        Progress({ value: 100, total: 100, type: ProgressType.Ring })
          .width(this.side).height(this.side).color(Palette.raised)
          .style({ strokeWidth: this.stroke })
        Progress({ value: this.readying.stepEnds * 100, total: 100, type: ProgressType.Ring })
          .width(this.side).height(this.side).color(alpha(Palette.signal, 0.35)).backgroundColor(Color.Transparent)
          .style({ strokeWidth: this.stroke })
        Progress({ value: this.readying.done * 100, total: 100, type: ProgressType.Ring })
          .width(this.side).height(this.side).color(Palette.signal).backgroundColor(Color.Transparent)
          .style({ strokeWidth: this.stroke })
      }
      .width(this.side)
      .height(this.side)
    }
  }
}

/**
 * The commands and skills of the agent his words go to, right above the box while it holds "/" and the start of a
 * name. A tap puts "/name " in the box.
 */
@ComponentV2
export struct CommandList {
  @Param radio: Radio | null = null;
  @Param list: CommandsView | null = null;
  @Event picked: (c: CommandOffer) => void = (c: CommandOffer) => {};

  /** The agent to take over for these to run from here, when the core says so. */
  takeOver(): DeskMember | null {
    const id = this.list !== null ? this.list.takeOver : null;
    if (id === null || this.radio === null) {
      return null;
    }
    const m = this.radio.member(id);
    return m === null ? null : m.agent;
  }

  /** Asked first: its terminal session ends. */
  askTakeOver(a: DeskMember): void {
    AlertDialog.show({
      title: takeOverTitle(a.callsign),
      message: Words.composer.takeOverMeans,
      backgroundColor: Palette.card,
      primaryButton: { value: Words.composer.cancel, fontColor: Palette.soft, action: () => {} },
      secondaryButton: {
        value: Words.composer.takeOver, fontColor: Palette.ink,
        action: () => {
          this.radio!.desk.takeOver(a.id);
          this.radio!.refresh();
        }
      }
    });
  }

  build() {
    if (this.list !== null) {
      Column() {
        Text(this.list.title).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.quiet)
          .padding({ left: 16, right: 16, top: 14, bottom: 4 })
        if (this.list.asking && this.list.items.length == 0) {
          Row() {
            LoadingProgress().width(20).height(20).color(Palette.soft)
          }
          .width('100%').height(44).justifyContent(FlexAlign.Center)
        } else if (this.list.note !== null) {
          // while it is being taken over, that is what it says, and then why not if it was not
          Row({ space: 12 }) {
            Text(this.takeOver() !== null ? (takingOverLine(this.takeOver()!.takingOver) ?? this.list.note) : this.list.note)
              .fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft).layoutWeight(1)
            if (this.takeOver() !== null && !(this.takeOver()!.takingOver instanceof DeskTakeOver_Taking)) {
              Text(Words.composer.takeOver).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .onClick(() => this.askTakeOver(this.takeOver()!))
            }
          }
          .width('100%')
          .alignItems(VerticalAlign.Top)
          .padding({ left: 16, right: 16, bottom: 14 })
        }
        if (this.list.items.length > 0) {
          List() {
            ForEach(this.list.items, (c: CommandOffer) => {
              ListItem() {
                Column({ space: 1 }) {
                  Row({ space: 6 }) {
                    Text('/' + c.name).fontSize(16).fontFamily(Inter.semibold).maxLines(1)
                      .fontColor(c.runs ? Palette.ink : Palette.soft)
                    if (c.hint !== null) {
                      Text(c.hint).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet).maxLines(1)
                        .textOverflow({ overflow: TextOverflow.Ellipsis }).flexShrink(1)
                    }
                    Blank()
                    if (c.agent !== null) {
                      AgentBadge({ text: c.agent.badge, colour: c.agent.colour, side: 16 })
                      Text(c.agent.callsign).fontSize(13).fontFamily(Inter.medium).fontColor(Palette.soft).maxLines(1)
                    } else if (c.kind !== null) {
                      Text(c.kind).fontSize(12).fontFamily(Inter.medium).fontColor(Palette.quiet)
                    }
                  }
                  .width('100%')
                  if (c.about.length > 0) {
                    Text(c.about).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.soft).maxLines(1)
                      .textOverflow({ overflow: TextOverflow.Ellipsis })
                  }
                }
                .width('100%')
                .alignItems(HorizontalAlign.Start)
                .padding({ left: 16, right: 16, top: 6, bottom: 6 })
                .onClick(() => this.picked(c))
              }
            }, (c: CommandOffer) => c.insert + (c.agent !== null ? c.agent.id : ''))
          }
          .constraintSize({ maxHeight: 5 * 50 + 6 })
          .padding({ bottom: 6 })
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .borderRadius(22)
      .backgroundColor(Palette.card)
    }
  }
}

/** The agents whose names hold the "@" word he is typing. */
@ComponentV2
export struct MentionList {
  @Param list: MentionsView | null = null;
  @Event picked: (m: MentionOffer) => void = (m: MentionOffer) => {};

  build() {
    if (this.list !== null) {
      List() {
        ForEach(this.list.items, (m: MentionOffer) => {
          ListItem() {
            Row({ space: 10 }) {
              AgentBadge({ text: m.agent.badge, colour: m.agent.colour, side: 24 })
              Text(m.agent.callsign).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
            }
            .width('100%')
            .height(48)
            .padding({ left: 16, right: 16 })
            .onClick(() => this.picked(m))
          }
        }, (m: MentionOffer) => m.agent.id)
      }
      .width('100%')
      .constraintSize({ maxHeight: 5 * 48 + 8 })
      .padding({ top: 4, bottom: 4 })
      .borderRadius(22)
      .backgroundColor(Palette.card)
    }
  }
}

/**
 * One quiet line above the buttons: what he is saying, who he is answering, or what the radio is doing. Before his
 * first words to nobody in particular, the hint of how to reach one agent.
 */
@ComponentV2
struct TalkingStatus {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;

  line(): string | null {
    const v = this.view!;
    if (v.composer.line !== null) {
      return v.composer.line;
    }
    const s = this.radio!.radioStatus;
    if (s instanceof RadioStatus_Listening) {
      return 'listening · tap to send';
    }
    if (s instanceof RadioStatus_Sending) {
      return 'sending';
    }
    if (s instanceof RadioStatus_Speaking) {
      return (s as RadioStatus_Speaking).callsign ?? 'airband';
    }
    return v.micReadying !== null ? v.micReadying.line : null;
  }

  @Builder
  toBadge() {
    if (this.view!.composer.agent !== null && this.radio!.member(this.view!.composer.agent!) !== null) {
      AgentBadge({
        text: this.radio!.member(this.view!.composer.agent!)!.agent.badge,
        colour: this.radio!.member(this.view!.composer.agent!)!.room.colour,
        side: 16
      })
    }
  }

  /** He opened the microphone and has not sent or taken back what he said. */
  micOpen(): boolean {
    return this.view!.mic == MicState.Open;
  }

  build() {
    if (this.radio !== null && this.view !== null) {
      if (this.radio.caption !== null && this.radio.heard.length == 0 && !this.micOpen()) {
        // what the voice is saying, the words lighting up as it says them
        Column() {
          CaptionLine({ caption: this.radio.caption })
        }
        .width('100%')
        .padding({ left: 8, right: 8 })
      } else if (this.radio.heard.length > 0) {
        Column({ space: 4 }) {
          if (this.view.composer.to !== null) {
            Row({ space: 5 }) {
              Text('to').fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.soft)
              this.toBadge()
              Text(this.view.composer.to).fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.soft)
            }
            .padding({ left: 10, right: 10, top: 3, bottom: 3 })
            .borderRadius(14)
            .backgroundColor(frosted(0.5))
          }
          // his own words, as he says them; a tap closes the microphone and puts them in the box to finish by hand
          Text('“' + this.radio.heard + '”')
            .fontSize(17)
            .fontFamily(Inter.medium)
            .fontColor(Palette.ink)
            .maxLines(2)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .textAlign(TextAlign.Center)
            .width('100%')
            .padding({ left: 14, right: 14, top: 4, bottom: 4 })
            .borderRadius(16)
            .backgroundColor(frosted(0.8))
            .onClick(() => this.radio!.recordToKeyboard())
          // his words are still on their way to the listening service: said quietly under them
          Text(this.radio.behind !== null ? VOICE.catchingUp : ' ')
            .fontSize(12).fontFamily(Inter.medium).fontColor(Palette.quiet).height(16)
            .opacity(this.radio.behind !== null ? 1 : 0)
            .animation({ duration: 200 })
            .hitTestBehavior(HitTestMode.None)
        }
        .width('100%')
        .padding({ left: 8, right: 8 })
      } else if (this.view.mic == MicState.Open && !this.view.micOpens && this.view.micReadying !== null) {
        // talking before the listening model is ready: what he says is kept, and heard once it is
        Text(this.view.micReadying.talking)
          .fontSize(14)
          .fontFamily(Inter.medium)
          .fontColor(Palette.soft)
          .maxLines(2)
          .textAlign(TextAlign.Center)
          .width('100%')
          .padding({ left: 14, right: 14, top: 5, bottom: 5 })
          .borderRadius(16)
          .backgroundColor(frosted(0.8))
      } else {
        Column({ space: 6 }) {
          // talking to nobody in particular, before his first words: how to reach one agent, or start one. After a
          // few turns with it up he knows it, and it is not shown again
          if (this.micOpen() && this.view.composer.hint !== null && Hints.micHintDue()) {
            Column({ space: 3 }) {
              Text(this.view.composer.hint.example === null ? VOICE.startOne : VOICE.nameAnAgent)
                .fontSize(15).fontStyle(FontStyle.Italic).fontColor(alpha(Palette.ink, 0.45)).textAlign(TextAlign.Center)
              Text(this.view.composer.hint.example !== null ? micExample(this.view.composer.hint.example) :
                VOICE.startExample)
                .fontSize(15).fontStyle(FontStyle.Italic).fontColor(alpha(Palette.ink, 0.45)).textAlign(TextAlign.Center)
            }
            .padding({ left: 24, right: 24, top: 4, bottom: 4 })
            // his first words take its place: he has used it once more
            .onDisAppear(() => {
              if (this.radio !== null && this.radio.heard.length > 0) {
                Hints.spokeWithMicHint();
              }
            })
          }
          Row({ space: 6 }) {
            if (this.view.composer.showsTo) {
              this.toBadge()
            }
            Text(this.line() ?? ' ').fontSize(14).fontFamily(Inter.medium)
              .fontColor(this.line() === null ? Palette.quiet : Palette.soft)
          }
          .height(26)
          .padding({ left: 12, right: 12 })
          .borderRadius(13)
          .backgroundColor(this.line() !== null ? frosted(0.5) : Color.Transparent)
          .onClick(() => {
            if (this.view!.mic == MicState.Shut) {
              this.radio!.pick(null);
            }
          })
        }
      }
    }
  }
}

@ComponentV2
export struct Bar {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Local typingOpen: boolean = false;
  @Local draft: string = '';
  @Local showQuick: boolean = false;
  /** Scrolled back in the chat: a thin bar at the very bottom takes him to the latest again. */
  @Param behind: boolean = false;
  @Event toLatest: () => void = () => {};
  @Local boxSend: BoxSend = BoxSend.None;
  /** The hint from the speaker button is up. */
  @Local speakerHint: boolean = false;
  /** He has just turned reading aloud on: a line says so for a moment. */
  @Local joined: boolean = false;
  private lastIntoBox: number = -1;
  /** What the send button's state is judged against: the latest message of his, how many of his are waiting
   * to go, and the last of his in the chat, as they were when it last looked. */
  private lastLatest: string = '';
  private lastSending: number = 0;
  private failed: string = '';
  private lastMine: string = '';
  private lastFeed: string = '';
  private wasCalling: boolean = false;
  private tickTimer: number = -1;
  private joinedTimer: number = -1;

  aboutToAppear(): void {
    const v = this.view;
    if (v !== null) {
      this.lastFeed = v.feed.length > 0 ? v.feed[v.feed.length - 1].id : '';
      this.wasCalling = v.calling;
      if (v.calling) {
        Hints.speakerUsed();
      }
    }
  }

  aboutToDisappear(): void {
    clearTimeout(this.tickTimer);
    clearTimeout(this.joinedTimer);
  }

  @Monitor('radio.typeNow')
  typeNow(): void {
    if (this.radio !== null && this.radio.typeNow) {
      this.radio.typeNow = false;
      this.typingOpen = true;
    }
  }

  /** The box opened: the keyboard comes up with it, as on the iPhone, and closes what lies over the chat. */
  @Monitor('typingOpen')
  typingOpened(): void {
    if (this.typingOpen) {
      if (this.radio !== null && this.radio.liveOpen) {
        this.radio.showLive(false);
      }
      setTimeout(() => {
        this.getUIContext().getFocusController().requestFocus('airband-box');
      }, 60);
    }
  }

  @Monitor('view')
  viewChanged(): void {
    const v = this.view;
    if (v === null) {
      return;
    }
    if (v.mic != MicState.Shut) {
      this.typingOpen = false;
    }
    this.followSend(v);
    this.followSpeaker(v);
    // what he said before he moved to the keyboard, made out: after what he has typed since
    const into = v.composer.intoBox;
    if (into !== null && into.turn != this.lastIntoBox) {
      this.lastIntoBox = into.turn;
      const gap = this.draft.length == 0 || this.draft.endsWith(' ') || this.draft.endsWith('\n') ? '' : ' ';
      this.draft = this.draft + gap + into.text;
      this.typingOpen = true;
      this.radio!.inBox(into.turn);
    }
  }

  /** Where his latest message from the box has got: its computer has it (a tick for a moment), or it was turned
   * away (try again). */
  followSend(v: DeskView): void {
    const latest = v.latest === null ? '' : v.latest.message + (v.latest.sending ? ':s' : '');
    let mine = '';
    for (let i = v.feed.length - 1; i >= 0; i--) {
      if (v.feed[i].his) {
        mine = v.feed[i].id + (v.feed[i].queued || v.feed[i].heldThere ? ':w' : '');
        break;
      }
    }
    if (this.boxSend == BoxSend.Going) {
      if (latest != this.lastLatest && v.latest !== null && !v.latest.sending) {
        this.sent(BoxSend.There);
      } else if (mine != this.lastMine && mine.endsWith(':w')) {
        // one waiting its turn (or held on his computer) has got there as far as he is concerned: the core
        // leaves it out of `latest`
        this.sent(BoxSend.There);
      } else if (v.sending.length > this.lastSending) {
        this.failed = v.sending[v.sending.length - 1].id;
        this.sent(BoxSend.Failed);
      }
    } else if (this.boxSend == BoxSend.Failed && !v.sending.some((o) => o.id == this.failed)) {
      // it has left the list since: sent once he said who it is for, or deleted
      this.sent(BoxSend.None);
    }
    this.lastLatest = latest;
    this.lastMine = mine;
    this.lastSending = v.sending.length;
  }

  sent(now: BoxSend): void {
    this.boxSend = now;
    clearTimeout(this.tickTimer);
    if (now == BoxSend.There) {
      // the tick goes after a moment
      this.tickTimer = setTimeout(() => {
        if (this.boxSend == BoxSend.There) {
          this.boxSend = BoxSend.None;
        }
      }, 800);
    }
  }

  /**
   * He has the speaker on, however he turned it on: the hint for it goes, and is due again only once he has gone a
   * long while without it. His first message this run is answered: the moment to say what the speaker does, once.
   */
  followSpeaker(v: DeskView): void {
    if (v.calling != this.wasCalling) {
      this.wasCalling = v.calling;
      if (v.calling) {
        Hints.speakerUsed();
        this.speakerHint = false;
      }
    }
    const last = v.feed.length > 0 ? v.feed[v.feed.length - 1] : null;
    const lastId = last === null ? '' : last.id;
    if (lastId == this.lastFeed) {
      return;
    }
    this.lastFeed = lastId;
    if (last === null || last.his || Hints.speakerShownNow || v.calling || v.mic != MicState.Shut ||
      this.radio!.caption !== null || !Hints.speakerHintDue()) {
      return;
    }
    if (!v.feed.some((m) => m.his && m.at >= Hints.since && m.at <= last.at)) {
      return;
    }
    Hints.speakerShownNow = true;
    Hints.speakerHinted();
    this.speakerHint = true;
  }

  /** Said once as he turns the speaker on, then gone. */
  sayJoined(on: boolean): void {
    this.joined = on;
    clearTimeout(this.joinedTimer);
    if (on) {
      this.joinedTimer = setTimeout(() => {
        this.joined = false;
      }, 3000);
    }
  }

  redraft(text: string): void {
    this.draft = text;
    if (text.trim().length > 0 && this.boxSend == BoxSend.There) {
      this.boxSend = BoxSend.None;
    }
    this.radio!.typing(text, this.view!.composer.agent);
  }

  listening(): boolean {
    const v = this.view!;
    return v.mic == MicState.Open || v.mic == MicState.Reply;
  }

  sendTyped(): void {
    this.showQuick = false;
    // not sent: the button tries the last of it again
    if (this.draft.trim().length == 0 && this.radio!.tray.length == 0 && this.boxSend == BoxSend.Failed) {
      const v = this.view!;
      if (v.sending.length > 0) {
        this.lastSending = v.sending.length;
        this.radio!.sendAgain(v.sending[v.sending.length - 1]);
        this.sent(BoxSend.Going);
        return;
      }
      this.boxSend = BoxSend.None;
    }
    // nothing typed: what he attached goes alone; with nothing attached either, the keyboard goes down
    if (this.draft.trim().length == 0) {
      if (this.radio!.tray.length > 0 || this.view!.composer.pasted !== null) {
        this.radio!.send('');
      } else {
        this.typingOpen = false;
      }
      return;
    }
    const back = this.radio!.send(this.draft);
    this.redraft(back ?? '');
    if (back === null) {
      // judged from here on: what the send itself changed is not its answer
      const v = this.view!;
      this.lastSending = v.sending.length;
      this.lastLatest = v.latest === null ? '' : v.latest.message + (v.latest.sending ? ':s' : '');
      this.sent(BoxSend.Going);
    }
  }

  /** What the send button shows: what he just sent, until it has gone, while the box is empty. */
  shows(): BoxSend {
    return this.draft.trim().length == 0 && this.radio!.tray.length == 0 ? this.boxSend : BoxSend.None;
  }

  /** Several agents' commands at once, each once per team, when his words go to no one agent: the core's rows. */
  commandRows(): Array<DeskCommandRow> | null {
    return this.view!.commands === null ? null : this.radio!.desk.commandRows();
  }

  @Builder
  quickPanel() {
    Column({ space: 8 }) {
      AttachTiles({ radio: this.radio, done: () => {
        this.showQuick = false;
      } })
      if ((this.draft.trim().length == 0 || this.draft.startsWith('/')) && this.view!.composer.commandsTitle.length > 0) {
        Row({ space: 12 }) {
          Glyph($r('app.media.ic_slash'), 22, Palette.ink)
          Text(this.view!.composer.commandsTitle).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink)
        }
        .width('100%')
        .height(56)
        .padding({ left: 16, right: 16 })
        .borderRadius(18)
        .backgroundColor(Palette.raised)
        .onClick(() => {
          // the commands: as if he had typed "/"
          this.showQuick = false;
          this.redraft('/');
          this.typingOpen = true;
        })
      }
    }
    .width('100%')
    .padding(10)
    .borderRadius(26)
    .backgroundColor(Palette.card)
  }

  @Builder
  typingRow() {
    Row({ space: 10 }) {
      Stack() {
        // an icon's tint is not redrawn when it changes on HarmonyOS: each look is its own node
        if (this.showQuick) {
          Row().width(22).height(3).borderRadius(1.5).backgroundColor(Palette.ground).rotate({ angle: 45 })
          Row().width(22).height(3).borderRadius(1.5).backgroundColor(Palette.ground).rotate({ angle: -45 })
        } else {
          Glyph($r('app.media.ic_add'), 24, Palette.ink)
        }
      }
      .width(54)
      .height(54)
      .borderRadius(27)
      .backgroundColor(this.showQuick ? Palette.ink : Palette.field)
      .onClick(() => {
        this.showQuick = !this.showQuick;
      })
      TextArea({ text: this.draft, placeholder: this.view!.composer.placeholder })
        .fontFamily(Inter.regular)
        .fontSize(17)
        .fontColor(Palette.ink)
        .placeholderColor(Palette.quiet)
        .caretColor(Palette.signal)
        .backgroundColor(frosted(0.8))
        .borderRadius(27)
        .constraintSize({ minHeight: 54, maxHeight: 4 * 24 + 30 })
        .padding({ left: 16, right: 16, top: 14, bottom: 14 })
        .layoutWeight(1)
        .id('airband-box')
        .defaultFocus(true)
        // the keyboard coming up closes what lies over the chat
        .onFocus(() => {
          if (this.radio!.liveOpen) {
            this.radio!.showLive(false);
          }
        })
        .onChange((t: string) => this.redraft(t))
      Stack() {
        if (this.draft.trim().length == 0 && this.shows() == BoxSend.None && this.view!.micReadying !== null) {
          MicRing({ readying: this.view!.micReadying, side: 62, stroke: 3 })
        }
        Stack() {
          // what he just sent shows on the button until it has gone; anything typed meanwhile is sent as usual
          if (this.shows() == BoxSend.Going) {
            LoadingProgress().width(26).height(26).color(Palette.ground)
          } else if (this.shows() == BoxSend.There) {
            Glyph($r('app.media.ic_check'), 24, Palette.ground)
          } else if (this.shows() == BoxSend.Failed) {
            Glyph($r('app.media.ic_refresh'), 24, Palette.ground)
          } else if (this.draft.trim().length == 0 && this.radio!.tray.length == 0 &&
            this.view!.composer.pasted === null) {
            Glyph($r('app.media.ic_mic'), 26, Palette.ink)
          } else {
            Glyph($r('app.media.ic_arrow_up'), 26, Palette.ground)
          }
        }
        .width(54)
        .height(54)
        .borderRadius(27)
        .backgroundColor(this.draft.trim().length == 0 && this.radio!.tray.length == 0 &&
          this.view!.composer.pasted === null && this.shows() == BoxSend.None ?
          Palette.raised : Palette.ink)
        .accessibilityText(this.shows() == BoxSend.Going ? 'Sending' : this.shows() == BoxSend.Failed ?
          'Not sent. Try again.' : '')
        .onClick(() => this.sendTyped())
      }
      .width(54)
      .height(54)
    }
    .width('100%')
    .padding({ left: 8, right: 8 })
  }

  @Builder
  buttons() {
    // the row, with the line said as he turns the speaker on hanging over its top
    Stack({ alignContent: Alignment.Top }) {
    Row() {
      // +: the commands; while he talks, the way out: a cross that closes the microphone and sends nothing
      Stack() {
      Stack() {
        if (this.view!.mic != MicState.Shut || this.showQuick) {
          // the cross, drawn: a tinted icon on the light circle did not show on HarmonyOS
          Row().width(24).height(3).borderRadius(1.5).backgroundColor(Palette.ground).rotate({ angle: 45 })
          Row().width(24).height(3).borderRadius(1.5).backgroundColor(Palette.ground).rotate({ angle: -45 })
        } else {
          Glyph($r('app.media.ic_add'), 28, Palette.ink)
        }
      }
      .width(56)
      .height(56)
      .borderRadius(28)
      .backgroundColor(this.view!.mic != MicState.Shut || this.showQuick ? Palette.ink : frosted(0.5))
      .onClick(() => {
        if (this.view!.mic != MicState.Shut) {
          this.radio!.cancelTalk();
        } else {
          this.showQuick = !this.showQuick;
        }
      })
      // something copied and not yet pasted: a small paste button over its corner (Paste.ets)
      if (this.view!.composer.paste && this.view!.mic == MicState.Shut) {
        PasteOffer({ radio: this.radio }).position({ x: 43, y: -27 })
      }
      }
      .width(56)
      .height(56)
      // the paste button reaches past the + : taps there still find it
      .responseRegion({ x: 0, y: -27, width: 83, height: 83 })
      Blank()
      // reading aloud, hands free: as large as the microphone beside it. Green while it is on. While he talks its
      // place is the way to add a photo or a video to what he is saying
      if (this.listening()) {
        AttachButton({ radio: this.radio })
      } else {
      Stack() {
        Stack() {
          if (this.view!.calling) {
            Glyph($r('app.media.ic_volume_up'), 34, Palette.ground)
          } else {
            Glyph($r('app.media.ic_volume_off'), 34, Palette.ink)
          }
        }
        .width(88)
        .height(88)
        .borderRadius(44)
        .backgroundColor(this.view!.calling ? Palette.signal : frosted(0.5))
        .accessibilityText(this.view!.calling ? 'Stop reading aloud' : labelWords(ButtonWords.ReadAloud))
        .onClick(() => {
          this.speakerHint = false;
          if (!this.view!.calling) {
            this.sayJoined(true);
            Platform.withMic(this.radio!, () => this.radio!.setCalling(true));
          } else {
            this.sayJoined(false);
            this.radio!.setCalling(false);
          }
        })
      }
      .width(96)
      .height(112)
      }
      Blank()
      // the microphone: open, it is the send button; nothing goes until he taps it
      Stack() {
        if (this.view!.micReadying !== null) {
          MicRing({ readying: this.view!.micReadying, side: 102 })
        } else if (this.listening()) {
          Circle().width(104).height(104).fill(alpha(Palette.signal, 0.25))
        }
        Stack() {
          if (this.listening()) {
            Glyph($r('app.media.ic_arrow_up'), 38, Palette.ground)
          } else if (!this.view!.micOpens) {
            Glyph($r('app.media.ic_mic'), 38, Palette.soft)
          } else {
            Glyph($r('app.media.ic_mic'), 38, Palette.ground)
          }
        }
        .width(88)
        .height(88)
        .borderRadius(44)
        .backgroundColor(this.listening() ? Palette.signal : (!this.view!.micOpens ? Palette.raised : Palette.ink))
        .accessibilityText(this.listening() ? 'Send what you said' : labelWords(ButtonWords.Talk))
        .onClick(() => {
          if (!this.view!.micOpens && !this.listening()) {
            return;
          }
          this.showQuick = false;
          if (this.listening()) {
            this.radio!.talk(null);
          } else {
            Platform.withMic(this.radio!, () => this.radio!.talk(null));
          }
        })
      }
      .width(104)
      .height(112)
      Blank()
      // the keyboard; while he talks, what he said so far goes into the box to carry on typing
      Stack() {
        Glyph($r('app.media.ic_keyboard'), 24, Palette.ink)
      }
      .width(56)
      .height(56)
      .borderRadius(28)
      .backgroundColor(frosted(0.5))
      .onClick(() => {
        if (this.listening()) {
          this.radio!.recordToKeyboard();
        }
        this.typingOpen = true;
      })
    }
    .width('100%')
    .padding({ left: 18, right: 18 })
    // said once when he joins, then gone: what the green button now does
    this.joinedLine()
    }
    .width('100%')
  }

  @Builder
  joinedLine() {
    if (this.joined) {
      Text(VOICE.speakerOn)
        .fontSize(13)
        .fontFamily(Inter.semibold)
        .fontColor(Palette.soft)
        .height(28)
        .padding({ left: 14, right: 14 })
        .borderRadius(14)
        .backgroundColor(frosted(0.9))
        .offset({ y: -30 })
        .transition(TransitionEffect.OPACITY.animation({ duration: 400 }))
    }
  }

  /** Scrolled back: a thin bar at the very bottom takes him to the latest again. */
  @Builder
  latestBar() {
    if (this.behind && !this.typingOpen && this.view !== null && this.view.feed.length > 0) {
      Row({ space: 5 }) {
        Glyph($r('app.media.ic_arrow_downward'), 12, Palette.soft)
        Text('latest').fontSize(12).fontFamily(Inter.semibold).fontColor(Palette.soft)
      }
      .height(24)
      .padding({ left: 14, right: 14 })
      .borderRadius(12)
      .backgroundColor(frosted(0.8))
      .accessibilityText('Go to the latest message')
      .transition(TransitionEffect.OPACITY.animation({ duration: 150 }))
      .offset({ y: 14 })
      .onClick(() => this.toLatest())
    }
  }

  private stalledAgent(): string | null {
    const menu = this.view?.agentMenu;
    if (!menu || menu.agent !== this.view?.focus.agent || !menu.items.some(item => item instanceof DeskMenuItem_Stop)) {
      return null;
    }
    const state = this.radio?.member(menu.agent)?.agent.state ?? this.view?.workers.find(worker => worker.id === menu.agent)?.state;
    return state === AgentState.Stalled ? menu.agent : null;
  }

  build() {
    if (this.radio !== null && this.view !== null) {
      // the bar, with the way back to the latest hanging off its foot
      Stack({ alignContent: Alignment.Bottom }) {
      Column({ space: 10 }) {
        if (this.radio.notice !== null) {
          Text(this.radio.notice.text)
            .fontSize(13)
            .fontFamily(Inter.regular)
            .fontColor(noticeColour(this.radio.notice))
            .width('100%')
            .padding({ left: 12, right: 12, top: 7, bottom: 7 })
            .borderRadius(12)
            .backgroundColor(frosted(0.5))
            .onClick(() => {
              if (this.radio!.notice !== null && this.radio!.notice.action == NoticeAction.OpenMicrophoneSettings) {
                Platform.openMicrophoneSettings(this.radio!);
              }
              this.radio!.notice = null;
            })
        }
        if (this.stalledAgent() !== null) {
          Button('Stop').onClick(() => {
            const agent = this.stalledAgent();
            if (agent !== null) this.radio!.call('It did not stop.', this.radio!.desk.stopAgentAsync(agent));
          })
        }
        if (this.view.asking !== null) {
          AskCard({ radio: this.radio, ask: this.view.asking })
        }
        if (this.view.noWayIn !== null) {
          NoWayIn({ radio: this.radio, shut: this.view.noWayIn })
        }
        if (this.showQuick) {
          this.quickPanel()
        }
        Tray({ radio: this.radio, sends: !this.listening() && !this.typingOpen })
        if (this.view.composer.pasted !== null) {
          PastedChip({
            radio: this.radio, pasted: this.view.composer.pasted,
            sends: !this.listening() && !this.typingOpen && this.radio.tray.length == 0
          })
        }
        // several agents' commands at once: each command once per team, with the pile of its agents
        if (this.typingOpen && this.commandRows() !== null) {
          CommandPileList({
            radio: this.radio, rows: this.commandRows()!, title: this.view.commands!.title, picked: (text: string) => {
              this.redraft(text);
              this.radio!.refresh();
            }
          })
        } else if (this.typingOpen && this.view.commands !== null) {
          CommandList({
            radio: this.radio, list: this.view.commands, picked: (c: CommandOffer) => {
              // one of another agent's: his words go to that agent now
              if (c.agent !== null && c.agent.id != this.view!.composer.agent) {
                this.radio!.look(c.agent.room, c.agent.id);
              }
              this.redraft(c.insert);
            }
          })
        }
        if (this.typingOpen && this.view.mentions !== null) {
          MentionList({ list: this.view.mentions, picked: (m: MentionOffer) => this.redraft(m.insert) })
        }
        if (this.typingOpen) {
          if (this.view.composer.sendTo !== null) {
            Row({ space: 5 }) {
              Text('to').fontSize(14).fontFamily(Inter.medium).fontColor(Palette.soft)
              if (this.view.composer.sendTo.badge !== null) {
                AgentBadge({ text: this.view.composer.sendTo.badge, colour: this.view.composer.sendTo.colour, side: 16 })
              } else {
                Row().width(10).height(10).borderRadius(3).backgroundColor(Palette.team(this.view.composer.sendTo.colour))
              }
              Text(this.view.composer.sendTo.name).fontSize(14).fontFamily(Inter.medium).fontColor(Palette.soft).maxLines(1)
              if (this.view.composer.sendTo.undo !== null) {
                Text('· ' + this.view.composer.sendTo.undo).fontSize(14).fontFamily(Inter.medium)
                  .fontColor(Palette.soft).maxLines(1)
              }
            }
            .padding({ left: 12, right: 12, top: 4, bottom: 4 })
            .borderRadius(14)
            .backgroundColor(frosted(0.5))
            .onClick(() => {
              if (this.view!.composer.sendTo!.undo !== null) {
                this.radio!.pick(null);
              }
            })
          }
          // the keyboard is up: a way to put it down, at the far right above the button that sends. Not over a
          // list that is open above the box
          if (this.view.commands === null && this.view.mentions === null && !this.showQuick) {
            Row() {
              Blank()
              Stack() {
                Glyph($r('app.media.ic_keyboard_hide'), 20, Palette.ink)
              }
              .width(44)
              .height(44)
              .borderRadius(22)
              .backgroundColor(frosted(0.8))
              .accessibilityText('Hide the keyboard')
              .onClick(() => {
                this.typingOpen = false;
              })
            }
            .width('100%')
            .padding({ right: 13 })
          }
          this.typingRow()
        } else {
          // while the panel is open it rests on the buttons: the line above them waits until it closes
          if (!this.showQuick) {
            TalkingStatus({ radio: this.radio, view: this.view })
          }
          // what the speaker does, once: a line of its own above the buttons, so it covers none of them
          if (this.speakerHint && !this.listening() && !this.showQuick) {
            Text(VOICE.speakerHint)
              .fontSize(14)
              .fontFamily(Inter.medium)
              .fontColor(Palette.ink)
              .constraintSize({ maxWidth: 320 })
              .padding({ left: 14, right: 14, top: 10, bottom: 10 })
              .borderRadius(14)
              .backgroundColor(frosted(0.95))
              .transition(TransitionEffect.OPACITY.animation({ duration: 250 }))
              .onClick(() => {
                this.speakerHint = false;
              })
          }
          this.buttons()
        }
      }
      .width('100%')
      .padding({ left: 8, right: 8, top: 6, bottom: 6 })
      this.latestBar()
      }
      .width('100%')
    }
  }
}
