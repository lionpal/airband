// Who is at work, at the foot of the chat, where a chat shows who is typing: their badges, a word, and three dots
// going (WorkingFoot.swift). What one of them is doing now comes up over its badge, typed out (the Ticker,
// TeamTicker.swift), one at a time. A tap on it slides up the live panel.
import { DeskWorker, workingWords } from '../core/airband_radio';
import { Palette, Inter } from '../core/Theme';
import { BadgePile } from './Marks';

/**
 * Shows what the agents at work are doing, one at a time: picks one, types its latest step out quickly, holds it
 * for a moment, takes it away, and moves on. Nothing here is kept or read aloud.
 */
@ObservedV2
export class Ticker {
  /** The agent whose step is showing, by id. */
  @Trace who: string | null = null;
  @Trace shown: string = '';
  private turn: number = 0;
  /** The last step shown for each agent, by id. */
  private told: Map<string, string> = new Map<string, string>();
  private timer: number = -1;
  private workers: () => Array<DeskWorker> = () => [];

  start(workers: () => Array<DeskWorker>): void {
    this.workers = workers;
    this.stop();
    this.next(0);
  }

  stop(): void {
    if (this.timer >= 0) {
      clearTimeout(this.timer);
      this.timer = -1;
    }
    this.who = null;
  }

  private next(wait: number): void {
    this.timer = setTimeout(() => this.pick(), wait);
  }

  private pick(): void {
    // only what is new: a step an agent is still on is shown once, not typed out again and again
    const busy = this.workers().filter((w) => w.doing !== null && this.told.get(w.id) !== w.doing);
    if (busy.length == 0) {
      this.next(700);
      return;
    }
    const pick = busy[this.turn % busy.length];
    this.turn += 1;
    const doing = pick.doing ?? '';
    this.told.set(pick.id, doing);
    this.shown = '';
    this.who = pick.id;
    this.type(doing, 0);
  }

  private type(doing: string, at: number): void {
    if (at < doing.length) {
      this.shown = doing.substring(0, at + 1);
      this.timer = setTimeout(() => this.type(doing, at + 1), 18);
      return;
    }
    this.timer = setTimeout(() => {
      this.who = null;
      this.next(900);
    }, 1700);
  }
}

/** The bubble itself: small, with a tail down to the badge it comes out of and a caret after the last letter. */
@ComponentV2
export struct DoingBubble {
  @Param text: string = '';
  @Local caret: boolean = true;
  private blink: number = -1;

  aboutToAppear(): void {
    this.blink = setInterval(() => {
      this.caret = !this.caret;
    }, 350);
  }

  aboutToDisappear(): void {
    clearInterval(this.blink);
  }

  build() {
    Stack({ alignContent: Alignment.BottomStart }) {
      // the tail, a corner of a square turned on its side, under the bubble
      Row()
        .width(7)
        .height(7)
        .backgroundColor('#1E2122')
        .rotate({ angle: 45 })
        .offset({ x: 8, y: 3.5 })
      Row({ space: 2 }) {
        Text(this.text)
          .fontSize(12)
          .fontFamily(Inter.medium)
          .fontColor(Palette.soft)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .flexShrink(1)
        Row().width(1.5).height(12).backgroundColor(Palette.signal).opacity(this.caret ? 1 : 0)
      }
      .padding({ left: 9, right: 9, top: 5, bottom: 5 })
      .backgroundColor('#1E2122')
      .borderRadius(9)
      .border({ width: 1, color: '#2E3133', radius: 9 })
      .constraintSize({ maxWidth: 300 })
    }
    .hitTestBehavior(HitTestMode.None)
  }
}

/** All of it: the bubble's room, the badges' line under it, and the room between and above them. */
export const WORKING_FOOT_HEIGHT: number = 2 + 26 + 6 + 24;

@ComponentV2
export struct WorkingFoot {
  @Param workers: Array<DeskWorker> = [];
  @Param ticker: Ticker | null = null;
  @Event opened: () => void = () => {};
  @Local beat: number = 0;
  /** How many badges are drawn; past that, the count says the rest. */
  private most: number = 5;
  /** How far along each badge sits from the one before (they overlap). */
  private step: number = 16;

  words(): string {
    let subagents = 0;
    this.workers.forEach((w) => {
      subagents += w.subagents;
    });
    return workingWords(this.workers.map((w) => w.callsign), subagents);
  }

  /** Where the agent whose turn it is sits among the badges shown, or -1. */
  at(): number {
    const t = this.ticker;
    if (t === null || t.who === null) {
      return -1;
    }
    return this.workers.slice(0, this.most).findIndex((w) => w.id == t.who);
  }

  build() {
    Column({ space: 6 }) {
      if (this.workers.length > 0) {
        // what the one whose turn it is is doing, over its own badge. Its room is kept whether it is there or not,
        // so the badges under it never move as it comes, goes, or its words change
        Stack({ alignContent: Alignment.BottomStart }) {
          if (this.at() >= 0) {
            DoingBubble({ text: this.ticker!.shown })
              // each badge is ringed, 4 wider than it is drawn, and overlaps the one before
              .offset({ x: this.at() * (this.step + 4) })
              .transition(TransitionEffect.OPACITY.animation({ duration: 180 }))
          }
        }
        .width('100%')
        .height(26)
        Row({ space: 10 }) {
          BadgePile({ agents: this.workers, most: this.most, step: this.step })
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
      }
    }
    .width('100%')
    .height(WORKING_FOOT_HEIGHT)
    .alignItems(HorizontalAlign.Start)
    .padding({ left: 6, top: 2 })
    .accessibilityText(this.words())
    .onClick(() => {
      if (this.workers.length > 0) {
        this.opened();
      }
    })
  }
}
