// The bottom of the chat (FeedView+Bar.swift): what he is told, who he is answering, and the buttons. Talk is the
// big one; beside it reading aloud, the keyboard, and + for the commands. What each does is the core's.
import {
  CommandOffer, CommandsView, DeskView, MentionOffer, MentionsView, MicState, NoteLevel, Readying, RadioStatus_Listening,
  RadioStatus_Sending, RadioStatus_Speaking, labelWords, ButtonWords
} from '../core/airband_radio';
import { Radio, Notice } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter, alpha } from '../core/Theme';
import { AgentBadge, Glyph, frosted } from './Marks';
import { AskCard } from './Messages';
import { AttachButton, AttachTiles, Tray } from './Tray';
import { PasteOffer, PastedChip } from './Paste';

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
  @Param list: CommandsView | null = null;
  @Event picked: (c: CommandOffer) => void = (c: CommandOffer) => {};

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
          Text(this.list.note).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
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

  build() {
    if (this.radio !== null && this.view !== null) {
      if (this.radio.heard.length > 0) {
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
          if (this.view.mic == MicState.Open && this.view.composer.hint !== null) {
            Column({ space: 3 }) {
              Text(this.view.composer.hint.example === null ? 'Hint: say what to work on, and where' :
                'Hint: say an agent’s name to talk to it directly')
                .fontSize(15).fontStyle(FontStyle.Italic).fontColor(alpha(Palette.ink, 0.45)).textAlign(TextAlign.Center)
              Text(this.view.composer.hint.example !== null ?
                'e.g. “' + this.view.composer.hint.example + ', check the tests”' :
                'e.g. “clone github.com/you/app and fix the sign-in”')
                .fontSize(15).fontStyle(FontStyle.Italic).fontColor(alpha(Palette.ink, 0.45)).textAlign(TextAlign.Center)
            }
            .padding({ left: 24, right: 24, top: 4, bottom: 4 })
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
  private lastIntoBox: number = -1;

  @Monitor('radio.typeNow')
  typeNow(): void {
    if (this.radio !== null && this.radio.typeNow) {
      this.radio.typeNow = false;
      this.typingOpen = true;
    }
  }

  /** The box opened: the keyboard comes up with it, as on the iPhone. */
  @Monitor('typingOpen')
  typingOpened(): void {
    if (this.typingOpen) {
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

  redraft(text: string): void {
    this.draft = text;
    this.radio!.typing(text, this.view!.composer.agent);
  }

  listening(): boolean {
    const v = this.view!;
    return v.mic == MicState.Open || v.mic == MicState.Reply;
  }

  sendTyped(): void {
    this.showQuick = false;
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
        .onChange((t: string) => this.redraft(t))
      Stack() {
        if (this.draft.trim().length == 0 && this.view!.micReadying !== null) {
          MicRing({ readying: this.view!.micReadying, side: 62, stroke: 3 })
        }
        Stack() {
          if (this.draft.trim().length == 0 && this.radio!.tray.length == 0 && this.view!.composer.pasted === null) {
            Glyph($r('app.media.ic_mic'), 26, Palette.ink)
          } else {
            Glyph($r('app.media.ic_arrow_up'), 26, Palette.ground)
          }
        }
        .width(54)
        .height(54)
        .borderRadius(27)
        .backgroundColor(this.draft.trim().length == 0 && this.radio!.tray.length == 0 && this.view!.composer.pasted === null ?
          Palette.raised : Palette.ink)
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
          if (!this.view!.calling) {
            Platform.withMic(this.radio!, () => this.radio!.setCalling(true));
          } else {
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
  }

  build() {
    if (this.radio !== null && this.view !== null) {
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
              this.radio!.notice = null;
            })
        }
        if (this.view.asking !== null) {
          AskCard({ radio: this.radio, ask: this.view.asking })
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
        if (this.typingOpen && this.view.commands !== null) {
          CommandList({
            list: this.view.commands, picked: (c: CommandOffer) => {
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
          TalkingStatus({ radio: this.radio, view: this.view })
          this.buttons()
        }
      }
      .width('100%')
      .padding({ left: 8, right: 8, top: 6, bottom: 6 })
    }
  }
}
