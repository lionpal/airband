// The first run (Onboarding.swift). First the coding agent he uses most; then a screen for each job the core lists
// (what writes his summaries, what listens, what speaks), each with a choice already made that needs nothing from
// him. The last screen puts airband on his computer and pairs the two. Which screen he is on, how many there are and
// what its buttons do are the core's (`DeskSettings.firstRun`).
import {
  FirstRun, FirstRunGo, FirstRunNext, FirstRunPage_Computer, FirstRunPage_Job, FirstRunPage_Tools, NoteLevel,
  jobWords, DownloadAsk
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words } from '../core/Theme';
import { Glyph } from './Marks';
import { ChoiceMode, ChoicePicker, TOOLS_HEADLINE, ToolsPicker } from './Choices';
import { JoinPage } from './Join';

function range(n: number): Array<number> {
  const all: Array<number> = [];
  for (let i = 0; i < n; i++) {
    all.push(i);
  }
  return all;
}

@Builder
function Headline(text: string) {
  Text(text).fontSize(30).fontFamily(Inter.bold).fontColor(Palette.ink).letterSpacing(-0.6).lineHeight(36)
}

/**
 * Pasting a link he was sent. Reading the clipboard is allowed only from the system's paste button, so the sheet
 * has one beside a box he can also paste into himself; the link goes as soon as it is there.
 */
@ComponentV2
export struct PasteSheet {
  @Param radio: Radio | null = null;
  @Param title: string = Words.desk.pasteLink;
  @Event closed: () => void = () => {};
  @Local link: string = '';
  @Local wrong: string | null = null;

  pair(text: string): void {
    if (text.trim().length == 0) {
      this.wrong = 'Copy the link first.';
      return;
    }
    this.wrong = this.radio!.pair(text);
    if (this.wrong === null) {
      this.closed();
    }
  }

  build() {
    Column({ space: 16 }) {
      Text(this.title).fontSize(20).fontFamily(Inter.semibold).fontColor(Palette.ink)
      TextInput({ text: this.link, placeholder: 'airband://…' })
        .fontFamily(Inter.regular)
        .fontSize(16)
        .fontColor(Palette.ink)
        .placeholderColor(Palette.quiet)
        .caretColor(Palette.signal)
        .backgroundColor(Palette.field)
        .borderRadius(12)
        .height(48)
        .onChange((t: string) => {
          this.link = t;
        })
        .onSubmit(() => this.pair(this.link))
      Row({ space: 12 }) {
        PasteButton({ icon: PasteIconStyle.LINES, text: PasteDescription.PASTE, buttonType: ButtonType.Capsule })
          .backgroundColor(Palette.raised)
          .fontColor(Palette.ink)
          .iconColor(Palette.ink)
          .height(48)
          .onClick((event: ClickEvent, result: PasteButtonOnClickResult) => {
            if (result == PasteButtonOnClickResult.SUCCESS) {
              this.link = Platform.pasted();
              this.pair(this.link);
            }
          })
        Text('Pair')
          .fontSize(16)
          .fontFamily(Inter.semibold)
          .fontColor(this.link.trim().length > 0 ? Palette.ground : Palette.soft)
          .textAlign(TextAlign.Center)
          .height(48)
          .layoutWeight(1)
          .borderRadius(24)
          .backgroundColor(this.link.trim().length > 0 ? Palette.ink : Palette.dim)
          .onClick(() => this.pair(this.link))
      }
      .width('100%')
      if (this.wrong !== null) {
        Text(this.wrong).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.red)
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
    .padding({ left: 20, right: 20, top: 24, bottom: 24 })
  }
}

/** The last step: put airband on his computer, then scan the code it shows. */
@ComponentV2
struct Computer {
  @Param radio: Radio | null = null;

  build() {
    Column({ space: 18 }) {
      Headline('Last, your computer.')
      Text('On the computer where your agents work, open').fontSize(16).fontFamily(Inter.regular).fontColor(Palette.soft)
      Column({ space: 14 }) {
        Text('airband.dev').fontSize(26).fontFamily('monospace').fontWeight(FontWeight.Medium).fontColor(Palette.signal)
        Text('Send to your computer')
          .fontSize(15)
          .fontFamily(Inter.semibold)
          .fontColor(Palette.ink)
          .textAlign(TextAlign.Center)
          .width('100%')
          .height(44)
          .borderRadius(12)
          .backgroundColor(Palette.raised)
          .onClick(() => Platform.share(this.radio!.abilityContext(), 'https://airband.dev'))
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding(16)
      .borderRadius(16)
      .backgroundColor(Palette.card)
      .border({ width: 1, color: Palette.raised, radius: 16 })
      Text('It shows how to install airband on that computer, then a code to scan.')
        .fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
      // for someone with no computer to pair yet
      Text(Words.desk.tryDemo).fontSize(15).fontFamily(Inter.medium).fontColor(Palette.quiet)
        .onClick(() => this.radio!.tryDemo())
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
  }
}

@ComponentV2
export struct Onboarding {
  @Param radio: Radio | null = null;
  @Local wrong: string | null = null;
  @Local pasting: boolean = false;
  private finishing: boolean = false;
  private joined: boolean = false;

  aboutToAppear(): void {
    this.radio!.desk.firstRunOpen(0);
    this.radio!.refresh();
  }

  aboutToDisappear(): void {
    this.radio!.desk.firstRunClose();
    this.radio!.refresh();
  }

  run(): FirstRun | null {
    const r = this.radio;
    if (r === null || r.view === null || r.view.settings === null) {
      return null;
    }
    const run = r.view.settings.firstRun;
    // paired on the computer's screen, by the scan or by a link, or in the demo
    if (run !== null && run.done && !this.finishing) {
      this.finishing = true;
      setTimeout(() => this.finish(), 0);
    }
    // paired from the first screen, by a code another of his devices showed, once the adding is closed: on to
    // what is this phone's own to choose, what listens and what speaks
    if (run !== null && !run.done && r.view.paired && !r.view.demo && r.join === null && !this.joined) {
      this.joined = true;
      setTimeout(() => {
        r.desk.firstRunJoined();
        r.refresh();
      }, 0);
    }
    return run;
  }

  leave(): void {
    this.radio!.setOnboarded();
  }

  /** Close, and fetch the models he chose that run on this phone while he uses the app. */
  fetch(): void {
    const r = this.radio!;
    r.work(r.desk.finishChoicesAsync(), (problem) => {
      if (problem !== null) {
        r.tell(problem, NoteLevel.Error);
      }
    });
    this.leave();
  }

  finish(): void {
    const r = this.radio!;
    r.refresh();
    const ask: DownloadAsk | null = r.view !== null && r.view.settings !== null ? r.view.settings.downloads : null;
    if (ask === null) {
      this.fetch();
      return;
    }
    AlertDialog.show({
      message: ask.title,
      backgroundColor: Palette.card,
      autoCancel: false,
      primaryButton: { value: 'Not now', fontColor: Palette.soft, action: () => this.leave() },
      secondaryButton: { value: ask.button, fontColor: Palette.ink, action: () => this.fetch() }
    });
  }

  next(): void {
    this.wrong = null;
    const go = this.radio!.desk.firstRunGo();
    if (go == FirstRunNext.Moved) {
      this.radio!.refresh();
    } else if (go == FirstRunNext.Finish) {
      this.finish();
    } else if (go == FirstRunNext.Scan) {
      Platform.scan(this.radio!);
    }
  }

  @Builder
  page(run: FirstRun) {
    if (run.page instanceof FirstRunPage_Tools) {
      Headline(TOOLS_HEADLINE)
      Text('airband runs on your computer. Which agent do you use there?')
        .fontSize(16).fontFamily(Inter.regular).fontColor(Palette.soft)
      ToolsPicker({ radio: this.radio, single: true })
    } else if (run.page instanceof FirstRunPage_Job) {
      Headline(jobWords((run.page as FirstRunPage_Job).job).headline)
      Text(jobWords((run.page as FirstRunPage_Job).job).label)
        .fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.quiet).margin({ top: 2 })
      ChoicePicker({ radio: this.radio, job: (run.page as FirstRunPage_Job).job, mode: ChoiceMode.Onboarding })
    } else if (run.page instanceof FirstRunPage_Computer) {
      Computer({ radio: this.radio })
    }
  }

  build() {
    Stack() {
      if (this.radio !== null && this.radio.join !== null) {
        // a code to add this phone was scanned: the adding takes the screen until it is over
        JoinPage({ radio: this.radio })
      } else if (this.run() !== null) {
        Column() {
          // how far through he is: a bar for each screen
          Row({ space: 6 }) {
            ForEach(range(this.run()!.steps), (i: number) => {
              Row()
                .height(4)
                .layoutWeight(1)
                .borderRadius(2)
                .backgroundColor(i <= this.run()!.at ? Palette.ink : Palette.raised)
            })
          }
          .width('100%')
          .padding({ top: 18, bottom: 20 })
          Scroll() {
            Column({ space: 16 }) {
              this.page(this.run()!)
            }
            .width('100%')
            .alignItems(HorizontalAlign.Start)
            .padding({ bottom: 16 })
          }
          .layoutWeight(1)
          .align(Alignment.Top)
          .scrollBar(BarState.Off)
          .edgeEffect(EdgeEffect.Spring)
          if (this.wrong !== null) {
            Text(this.wrong).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.red).margin({ bottom: 10 })
          }
          Row({ space: 10 }) {
            if (this.run()!.go == FirstRunGo.Scan) {
              Glyph($r('app.media.ic_qr_scan'), 22, Palette.ground)
            }
            Text(this.run()!.go == FirstRunGo.Scan ? 'Scan the code' : 'Continue')
              .fontSize(18).fontFamily(Inter.semibold).fontColor(Palette.ground)
          }
          .width('100%')
          .height(56)
          .justifyContent(FlexAlign.Center)
          .borderRadius(18)
          .backgroundColor(this.run()!.canGo ? Palette.ink : Palette.dim)
          .onClick(() => {
            if (this.run()!.canGo) {
              this.next();
            }
          })
          // on the first screen, whichever that is: he has airband on another device already, which adds this one, with
          // no setup here
          if (this.run()!.at === 0 && !this.radio!.view!.paired) {
            Text(Words.join.already)
              .fontSize(18)
              .fontFamily(Inter.semibold)
              .fontColor(Palette.ink)
              .textAlign(TextAlign.Center)
              .width('100%')
              .height(56)
              .margin({ top: 10 })
              .borderRadius(18)
              .backgroundColor(Palette.raised)
              .onClick(() => Platform.scan(this.radio!))
          }
          Row() {
            if (this.run()!.back) {
              Text('Back').fontSize(15).fontFamily(Inter.medium).fontColor(Palette.quiet)
                .onClick(() => {
                  this.radio!.desk.firstRunBack();
                  this.radio!.refresh();
                })
            }
            Blank()
            if (this.run()!.paste) {
              Text(Words.desk.pasteLink).fontSize(15).fontFamily(Inter.medium).fontColor(Palette.quiet)
                .onClick(() => {
                  this.pasting = true;
                })
            }
          }
          .width('100%')
          .height(30)
          .margin({ top: 12 })
        }
        .width('100%')
        .height('100%')
        .padding({ left: 24, right: 24, bottom: 16 })
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor(Palette.ground)
    .bindSheet(this.pasting, this.pasteSheet(), {
      height: SheetSize.FIT_CONTENT,
      backgroundColor: Palette.sheet,
      showClose: true,
      onDisappear: () => {
        this.pasting = false;
      }
    })
  }

  @Builder
  pasteSheet() {
    PasteSheet({
      radio: this.radio, closed: () => {
        this.pasting = false;
      }
    })
  }
}
