// Questions put before something that cannot be taken back, as TakeOver.swift asks them on the iPhone: taking an
// agent over from its terminal, stopping what one is doing (the core holds that question, `view.stopping`), giving
// one back to a terminal, and moving one to another computer. With them, what is said where he types when the
// agent he is looking at cannot be sent messages (NoWayIn.swift), the answers to a question an answer from here
// would not count for (Answers.swift `takeOver`), and the default computer when the core asks for one.
import {
  AnswerButton, ChatMessage, DeskComputer, DeskGivenBack, DeskMember, DeskNoWayIn, DeskStopAsk, DeskTakeOver_Failed,
  DeskTakeOver_Taking, DeskView, Tapped_YourCall, agentNamed, answerButtons
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words } from '../core/Theme';
import { frosted } from './Marks';

/** The line an agent's row shows while a take-over he asked for is under way, or why it failed; nothing otherwise. */
export function takingOverLine(a: DeskMember): string | null {
  const t = a.takingOver;
  if (t instanceof DeskTakeOver_Taking) {
    return 'Taking over…';
  }
  if (t instanceof DeskTakeOver_Failed) {
    return (t as DeskTakeOver_Failed).why;
  }
  return null;
}

/** A take-over he asked for is under way: it is not asked for again meanwhile. */
export function beingTakenOver(a: DeskMember): boolean {
  return a.takingOver instanceof DeskTakeOver_Taking;
}

/** Asks before an agent he started in a terminal is taken over, and takes it over when he says so. */
export function askTakeOver(radio: Radio, a: DeskMember): void {
  AlertDialog.show({
    title: 'Take over ' + a.callsign + '?',
    message: 'Its terminal session ends and airband carries on the same conversation.',
    backgroundColor: Palette.card,
    autoCancel: false,
    primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => {} },
    secondaryButton: {
      value: 'Take over', fontColor: Palette.ink,
      action: () => radio.call('It was not taken over.', radio.desk.takeOverAsync(a.id))
    }
  });
}

/** Give an agent its computer runs back to a terminal of his: what carries it on there is shown, to copy. */
export function giveBack(radio: Radio, agent: string): void {
  radio.desk.giveBackAsync(agent).then((given: DeskGivenBack) => {
    radio.refresh();
    AlertDialog.show({
      title: 'Carry it on in a terminal',
      message: given.command,
      backgroundColor: Palette.card,
      primaryButton: { value: 'Done', fontColor: Palette.soft, action: () => {} },
      secondaryButton: { value: 'Copy', fontColor: Palette.ink, action: () => Platform.copy(given.command) }
    });
  }).catch((e: Error) => {
    radio.call('It was not given back.', Promise.reject(e));
  });
}

/**
 * Asks before an agent's whole session goes to another of his computers, with its work or without: it carries on
 * there, and ends where it was once it is running.
 */
export function askMoveToComputer(radio: Radio, a: DeskMember, to: DeskComputer): void {
  const v = radio.view;
  const there = v === null || a.station === null ? undefined : v.stations.find((c) => c.id == a.station);
  const from = there === undefined || there.name.length == 0 ? 'its computer' : there.name;
  AlertDialog.show({
    title: 'Move ' + a.callsign + ' to ' + to.name + '?',
    message: 'It carries on there and ends on ' + from + ' once it’s running. Its work is its branch and what ' +
      'isn’t committed yet.',
    backgroundColor: Palette.card,
    autoCancel: false,
    buttonDirection: DialogButtonDirection.VERTICAL,
    buttons: [
      {
        value: 'With its work', fontColor: Palette.ink,
        action: () => radio.call('It did not move.', radio.desk.moveToComputerAsync(a.id, to.id, true))
      },
      {
        value: 'Conversation only', fontColor: Palette.ink,
        action: () => radio.call('It did not move.', radio.desk.moveToComputerAsync(a.id, to.id, false))
      },
      { value: 'Cancel', fontColor: Palette.soft, action: () => {} }
    ]
  });
}

/**
 * Said where he types, before he does: the agent he is looking at cannot be sent messages, and the way to make it
 * one that can. What he sends it anyway is kept in the chat as not delivered.
 */
@ComponentV2
export struct NoWayIn {
  @Param radio: Radio | null = null;
  @Param shut: DeskNoWayIn | null = null;

  agent(): DeskMember | null {
    const m = this.radio!.member(this.shut!.agent);
    return m === null ? null : m.agent;
  }

  build() {
    if (this.radio !== null && this.shut !== null) {
      Row({ space: 12 }) {
        // while it is being taken over, that is what it says, and then why not if it was not
        Text(this.agent() !== null ? (takingOverLine(this.agent()!) ?? this.shut.line) : this.shut.line)
          .fontSize(13)
          .fontFamily(Inter.regular)
          .fontColor(Palette.soft)
          .layoutWeight(1)
        if (this.shut.takeOver && this.agent() !== null && !beingTakenOver(this.agent()!)) {
          Text('Take over')
            .fontSize(13)
            .fontFamily(Inter.semibold)
            .fontColor(Palette.ink)
            .onClick(() => askTakeOver(this.radio!, this.agent()!))
        }
      }
      .width('100%')
      .padding({ left: 12, right: 12, top: 7, bottom: 7 })
      .borderRadius(12)
      .backgroundColor(frosted(0.5))
    }
  }
}

/** The agent that asked, when the core says an answer from here would not count (`answerApart`). */
export function apartAgent(radio: Radio | null, m: ChatMessage | null): DeskMember | null {
  if (radio === null || m === null || !m.answerApart || m.agent === null) {
    return null;
  }
  const found = radio.member(m.agent);
  return found === null ? null : found.agent;
}

@Builder
function noRespond() {
}

/**
 * In place of a question's answers, when an answer from here would not count: why, and the answers to tap, each of
 * which takes the agent over first and then gives it. While it is being taken over, that is what it says. Under
 * them, as under every question, his own words (`respond`, drawn by the question): they go to the agent as any
 * message does.
 */
@ComponentV2
export struct AnswerApart {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @BuilderParam respond: () => void = noRespond;

  agent(): DeskMember | null {
    return apartAgent(this.radio, this.m);
  }

  row(): Array<AnswerButton> {
    const m = this.m;
    return m === null ? [] : answerButtons(m.permission, m.options, m.recommended);
  }

  handBack(): AnswerButton | null {
    const b = this.row().find((b) => b.tapped instanceof Tapped_YourCall);
    return b === undefined ? null : b;
  }

  /** The answer he tapped, given once its agent is taken over: asked first. */
  ask(b: AnswerButton): void {
    const a = this.agent();
    if (a === null) {
      return;
    }
    const radio = this.radio!;
    const m = this.m!;
    AlertDialog.show({
      title: agentNamed(a.callsign).takeOverTitle,
      message: Words.feed.takeOverAnswerLine,
      backgroundColor: Palette.card,
      autoCancel: false,
      primaryButton: { value: Words.feed.cancel, fontColor: Palette.soft, action: () => {} },
      secondaryButton: {
        value: Words.feed.takeOverAndAnswer, fontColor: Palette.ink,
        action: () => radio.call('It was not taken over.', radio.desk.takeOverAndAnswerAsync(m.id, b.tapped))
      }
    });
  }

  build() {
    if (this.agent() !== null) {
      Column({ space: 10 }) {
        Text(takingOverLine(this.agent()!) ?? Words.feed.answerApart)
          .fontSize(14)
          .fontFamily(Inter.regular)
          .fontColor(Palette.soft)
        if (!beingTakenOver(this.agent()!)) {
          ForEach(this.row().filter((b) => !(b.tapped instanceof Tapped_YourCall)), (b: AnswerButton) => {
            Text(b.words)
              .fontSize(15)
              .fontFamily(Inter.semibold)
              .fontColor(Palette.ink)
              .textAlign(TextAlign.Center)
              .maxLines(2)
              .width('100%')
              .constraintSize({ minHeight: 46 })
              .padding({ left: 12, right: 12, top: 6, bottom: 6 })
              .backgroundColor(Palette.raised)
              .borderRadius(16)
              .onClick(() => this.ask(b))
          }, (b: AnswerButton) => b.words)
        }
        // his own words, wide, with the keyboard and the hand-back as small squares beside them
        Row({ space: 10 }) {
          this.respond()
          if (!beingTakenOver(this.agent()!) && this.handBack() !== null) {
            Text(this.handBack()!.stacked !== null ? this.handBack()!.stacked : this.handBack()!.words)
              .fontSize(12)
              .fontFamily(Inter.bold)
              .fontColor(Palette.ink)
              .textAlign(TextAlign.Center)
              .width(46)
              .height(46)
              .backgroundColor(Palette.raised)
              .borderRadius(16)
              .onClick(() => this.ask(this.handBack()!))
          }
        }
        .width('100%')
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
    }
  }
}

/**
 * The questions the core puts to him whatever screen asked: stopping what an agent is doing (`view.stopping`,
 * naming it and its computer), and, with several computers and none chosen, which is the default one, asked once
 * before anything can be sent. Draws nothing itself.
 */
@ComponentV2
export struct CoreAsks {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  /** The stop question he has been shown, until the core lets it go: it is not put to him twice. */
  private stopShown: string = '';
  private mainShown: boolean = false;

  @Monitor('view')
  changed(): void {
    const v = this.view;
    if (v === null || this.radio === null) {
      return;
    }
    this.stop(v.stopping);
    if (!v.chooseMain) {
      this.mainShown = false;
    } else if (!this.mainShown && v.stations.length > 0) {
      this.mainShown = true;
      this.chooseMain(v);
    }
  }

  stop(asking: DeskStopAsk | null): void {
    if (asking === null) {
      this.stopShown = '';
      return;
    }
    const key = asking.agent + '\n' + asking.title;
    if (key == this.stopShown) {
      return;
    }
    this.stopShown = key;
    const radio = this.radio!;
    AlertDialog.show({
      title: asking.title,
      message: asking.line,
      backgroundColor: Palette.card,
      autoCancel: false,
      primaryButton: {
        value: 'Cancel', fontColor: Palette.soft, action: () => {
          radio.desk.cancelStop();
          radio.refresh();
        }
      },
      secondaryButton: {
        value: 'Stop', fontColor: Palette.red,
        action: () => radio.call('It did not stop.', radio.desk.confirmStopAsync())
      }
    });
  }

  /** Each computer named as the core names it to him. */
  chooseMain(v: DeskView): void {
    const radio = this.radio!;
    ActionSheet.show({
      title: 'Default computer',
      message: 'New agents start here.',
      autoCancel: false,
      backgroundColor: Palette.card,
      sheets: v.stations.map((c: DeskComputer): SheetInfo => {
        return {
          title: c.name, action: () => {
            if (c.id.length > 0) {
              radio.desk.setMainComputer(c.id);
              radio.refresh();
            }
          }
        };
      })
    });
  }

  build() {
    Column().width(0).height(0)
  }
}
