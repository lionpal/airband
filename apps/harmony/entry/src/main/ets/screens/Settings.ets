// Settings (Settings.swift): a grouped list as the iPhone's, each row opening its own page. A row for each job the
// core lists (what listens, what speaks, what writes the summaries) opens the same picker the first run showed; then
// his coding agents, whole messages, his computers with the way to add one, support and the legal pages. While it is
// open the core says what its choices show (`settingsOpen`). Its words are the core's (`settingsWords`).
import { ChoiceJob, DeskComputer, DeskJob, Role, errorWords, RadioException, jobWords } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { Glyph } from './Marks';
import { ChoiceMode, ChoicePicker, ToolsPicker } from './Choices';
import { ClientsPage, JoinPage, JoinShow } from './Join';
import { PasteSheet } from './Onboarding';
import { NEW_AGENTS_TITLE, NewAgentsSettings } from './NewAgentsSettings';
import { util } from '@kit.ArkTS';

enum PageKind {
  List,
  Job,
  Brief,
  Tools,
  Thanks,
  Invite,
  Clients,
  NewAgents
}

class Page {
  kind: PageKind;
  job: ChoiceJob = ChoiceJob.Reads;

  constructor(kind: PageKind, job?: ChoiceJob) {
    this.kind = kind;
    if (job !== undefined) {
      this.job = job;
    }
  }
}

const W = Words.settings;

function title(page: Page): string {
  switch (page.kind) {
    case PageKind.Job:
      return jobWords(page.job).title;
    case PageKind.Brief:
      return W.summaryBrief;
    case PageKind.Tools:
      return W.codingAgents;
    case PageKind.Thanks:
      return W.acknowledgments;
    case PageKind.Invite:
      return Words.join.pairNew;
    case PageKind.Clients:
      return Words.join.clients;
    case PageKind.NewAgents:
      return NEW_AGENTS_TITLE;
    default:
      return W.settings;
  }
}

@Builder
function RowRule() {
  Divider().color(Palette.rule).strokeWidth(0.5).margin({ left: 18, right: 14 })
}

@Builder
function Heading(text: string) {
  Text(text).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.soft).margin({ left: 18, top: 22 })
}

@Builder
function Footer(text: string) {
  Text(text).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet).margin({ left: 18, right: 18, top: 8 })
}

/** A row that opens a page: what it is, what is chosen for it now, and the chevron. */
@Builder
function NavRow(name: string, now: string, tap: () => void) {
  Row({ space: 10 }) {
    Text(name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
    Text(now).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.soft).maxLines(1)
      .textOverflow({ overflow: TextOverflow.Ellipsis }).textAlign(TextAlign.End).layoutWeight(1)
    Glyph($r('app.media.ic_chevron_right'), 22, Palette.soft)
  }
  .width('100%')
  .constraintSize({ minHeight: 56 })
  .padding({ left: 18, right: 12 })
  .onClick(tap)
}

@Builder
function LinkRow(name: string, tap: () => void) {
  Text(name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.signal)
    .width('100%').constraintSize({ minHeight: 56 }).padding({ left: 18, right: 18 })
    .onClick(tap)
}

@Builder
function SwitchRow(name: string, on: boolean, set: (on: boolean) => void) {
  Row() {
    Text(name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).layoutWeight(1)
    Toggle({ type: ToggleType.Switch, isOn: on })
      .selectedColor(Palette.signal)
      .switchPointColor('#FFFFFF')
      .onChange((now: boolean) => set(now))
  }
  .width('100%')
  .constraintSize({ minHeight: 56 })
  .padding({ left: 18, right: 14, top: 6, bottom: 6 })
}

/** How the summaries are written: his own instructions, saved when he says, or the usual ones back. */
@ComponentV2
struct BriefPage {
  @Param radio: Radio | null = null;
  @Local text: string = '';
  @Local kept: string = '';
  @Local wrong: string | null = null;

  aboutToAppear(): void {
    const s = this.radio!.view !== null ? this.radio!.view.settings : null;
    this.kept = s !== null ? s.brief : '';
    this.text = this.kept;
  }

  build() {
    Column({ space: 10 }) {
      TextArea({ text: this.text })
        .fontFamily(Inter.regular)
        .fontSize(15)
        .fontColor(Palette.ink)
        .caretColor(Palette.signal)
        .backgroundColor(Palette.field)
        .borderRadius(12)
        .width('100%')
        .layoutWeight(1)
        .onChange((t: string) => {
          this.text = t;
        })
      if (this.wrong !== null) {
        Text(this.wrong).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.red)
      }
      Row() {
        Text(W.reset).fontSize(16).fontFamily(Inter.medium).fontColor(Palette.soft).padding(10)
          .onClick(() => {
            AlertDialog.show({
              message: W.resetQuestion,
              backgroundColor: Palette.card,
              primaryButton: { value: W.cancel, fontColor: Palette.soft, action: () => {} },
              secondaryButton: {
                value: W.reset, fontColor: Palette.red, action: () => {
                  this.radio!.desk.resetSummaryBrief();
                  this.radio!.refresh();
                  this.aboutToAppear();
                }
              }
            });
          })
        Blank()
        Text(W.save).fontSize(16).fontFamily(Inter.semibold).fontColor(this.text != this.kept ? Palette.signal : Palette.dim)
          .padding(10)
          .onClick(() => {
            if (this.text == this.kept) {
              return;
            }
            try {
              this.radio!.desk.setSummaryBrief(this.text);
              this.kept = this.text;
              this.wrong = null;
            } catch (e) {
              this.wrong = e instanceof RadioException ? errorWords((e as RadioException).error) : W.notSaved;
            }
            this.radio!.refresh();
          })
      }
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .padding({ left: 20, right: 20, top: 12, bottom: 12 })
  }
}

@ComponentV2
export struct Settings {
  @Param radio: Radio | null = null;
  @Event closed: () => void = () => {};
  @Local pages: Array<Page> = [new Page(PageKind.List)];
  @Local pasting: boolean = false;

  aboutToAppear(): void {
    this.radio!.desk.settingsOpen(true);
    this.radio!.refresh();
  }

  aboutToDisappear(): void {
    this.radio!.desk.settingsOpen(false);
    this.radio!.refresh();
  }

  page(): Page {
    return this.pages[this.pages.length - 1];
  }

  open(p: Page): void {
    this.pages = this.pages.concat([p]);
  }

  back(): void {
    if (this.pages.length > 1) {
      this.pages = this.pages.slice(0, this.pages.length - 1);
    } else {
      this.closed();
    }
  }

  /** What writes the summaries sits last, right above how it is told to write them. */
  jobs(): Array<DeskJob> {
    const v = this.radio!.view;
    const all = v !== null && v.settings !== null ? v.settings.jobs : [];
    return all.filter((j) => j.job != ChoiceJob.Reads).concat(all.filter((j) => j.job == ChoiceJob.Reads));
  }

  forget(c: DeskComputer): void {
    AlertDialog.show({
      title: W.forget + ' ' + c.name + '?',
      message: W.forgetNote,
      backgroundColor: Palette.card,
      primaryButton: { value: W.cancel, fontColor: Palette.soft, action: () => {} },
      secondaryButton: { value: W.forget, fontColor: Palette.red, action: () => this.radio!.forget(c.id) }
    });
  }

  mainMenu(): Array<MenuElement> {
    const v = this.radio!.view!;
    return v.stations.map((c: DeskComputer): MenuElement => {
      return {
        value: c.name, action: () => {
          this.radio!.desk.setMainComputer(c.id);
          this.radio!.refresh();
        }
      };
    });
  }

  thanks(): string {
    try {
      const bytes = getContext(this).resourceManager.getRawFileContentSync('licences/inter.txt');
      return util.TextDecoder.create('utf-8').decodeToString(bytes);
    } catch (e) {
      return '';
    }
  }

  @Builder
  list() {
    if (this.radio !== null && this.radio.view !== null) {
      Scroll() {
        Column() {
          Column() {
            ForEach(this.jobs(), (j: DeskJob, i: number) => {
              if (i > 0) {
                RowRule()
              }
              NavRow(jobWords(j.job).title, j.chosen, () => this.open(new Page(PageKind.Job, j.job)))
            }, (j: DeskJob) => j.job.toString() + j.chosen)
            if (this.jobs().length > 0) {
              RowRule()
            }
            NavRow(W.summaryBrief, '', () => this.open(new Page(PageKind.Brief)))
          }
          .width('100%').margin({ top: 20 }).borderRadius(26).backgroundColor(Palette.sheetCard).clip(true)

          Column() {
            NavRow(W.codingAgents, this.radio.view.tools.map((t) => t.name).join(', '), () => this.open(new Page(PageKind.Tools)))
            // what a new agent airband starts is set to, for each coding tool, on all his computers
            RowRule()
            NavRow(NEW_AGENTS_TITLE, '', () => this.open(new Page(PageKind.NewAgents)))
          }
          .width('100%').margin({ top: 20 }).borderRadius(26).backgroundColor(Palette.sheetCard).clip(true)

          Column() {
            SwitchRow(W.showWhole, this.radio.showWhole, (on: boolean) => this.radio!.keepShowWhole(on))
          }
          .width('100%').margin({ top: 20 }).borderRadius(26).backgroundColor(Palette.sheetCard).clip(true)
          Footer(W.showWholeNote)

          if (this.radio.view.stations.length > 0 && !this.radio.view.demo && this.radio.view.settings !== null) {
            Heading(W.experimental)
            Column() {
              // off until he turns it on; on, his computers are introduced to each other
              SwitchRow(W.peers, this.radio.view.settings.peers, (on: boolean) => {
                this.radio!.desk.setPeers(on);
                this.radio!.refresh();
              })
              if (this.radio.view.settings.peers) {
                RowRule()
                SwitchRow(W.peersStart, this.radio.view.settings.peersStart, (on: boolean) => {
                  this.radio!.desk.setPeersStart(on);
                  this.radio!.refresh();
                })
                RowRule()
                SwitchRow(W.peersMove, this.radio.view.settings.peersMove, (on: boolean) => {
                  this.radio!.desk.setPeersMove(on);
                  this.radio!.refresh();
                })
              }
            }
            .width('100%').margin({ top: 20 }).borderRadius(26).backgroundColor(Palette.sheetCard).clip(true)
          }

          // his computers, each with an x to forget it, and the way to pair another under them
          Heading(W.computers)
          Column() {
            if (this.radio.view.severalComputers) {
              Row() {
                Text(W.mainComputer).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).layoutWeight(1)
                Text(this.radio.view.stations.find((c) => c.id == this.radio!.view!.mainComputer)?.name ?? W.notChosen)
                  .fontSize(17).fontFamily(Inter.regular).fontColor(Palette.soft).maxLines(1)
                Glyph($r('app.media.ic_expand_more'), 18, Palette.soft)
              }
              .width('100%')
              .constraintSize({ minHeight: 56 })
              .padding({ left: 18, right: 14 })
              .bindMenu(this.mainMenu())
              RowRule()
            }
            ForEach(this.radio.view.stations, (c: DeskComputer) => {
              Row() {
                Text(c.name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis }).layoutWeight(1)
                if (!this.radio!.view!.demo) {
                  Stack() {
                    Glyph($r('app.media.ic_close'), 14, Palette.soft)
                  }
                  .width(28)
                  .height(28)
                  .borderRadius(14)
                  .backgroundColor(Palette.raised)
                  .accessibilityText(W.forget + ' ' + c.name)
                  .onClick(() => this.forget(c))
                }
              }
              .width('100%')
              .constraintSize({ minHeight: 56 })
              .padding({ left: 18, right: 10 })
              RowRule()
            }, (c: DeskComputer) => c.id + c.name)
            // the camera takes the code `airband pair` shows, and the one another of his airband apps shows
            Row({ space: 16 }) {
              Glyph($r('app.media.ic_qr_scan'), 26, Palette.signal)
              Text(Words.join.add).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.signal)
            }
            .width('100%')
            .constraintSize({ minHeight: 56 })
            .padding({ left: 18, right: 18 })
            .onClick(() => Platform.scan(this.radio!))
            RowRule()
            // the other way in, for a link sent to the phone: smaller, under the scan
            Text(Words.desk.pasteLink).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
              .width('100%').constraintSize({ minHeight: 52 }).padding({ left: 18, right: 18 })
              .onClick(() => {
                this.pasting = true;
              })
            // an invitation for a new device to scan, or paste: this one adds it to his computers
            if (this.radio.view.stations.length > 0 && !this.radio.view.demo) {
              RowRule()
              Row({ space: 16 }) {
                Glyph($r('app.media.ic_phone'), 26, Palette.signal)
                Text(Words.join.pairNew).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.signal)
              }
              .width('100%')
              .constraintSize({ minHeight: 56 })
              .padding({ left: 18, right: 18 })
              .onClick(() => this.open(new Page(PageKind.Invite)))
            }
            if (this.radio.view.demo) {
              RowRule()
              Text(W.leaveDemo).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.red)
                .width('100%').constraintSize({ minHeight: 52 }).padding({ left: 18, right: 18 })
                .onClick(() => {
                  this.radio!.leaveDemo();
                  this.closed();
                })
            }
          }
          .width('100%').margin({ top: 20 }).borderRadius(26).backgroundColor(Palette.sheetCard).clip(true)
          if (this.radio.view.severalComputers) {
            Footer(W.mainComputerNote)
          }
          Footer(Words.desk.howToPairBefore + Words.desk.pairCommand + Words.desk.howToPairAfter + ' ' + W.keepLinkPrivate)
          if (this.radio.view.paired && !this.radio.view.demo) {
            Column() {
              NavRow(Words.join.clients, '', () => this.open(new Page(PageKind.Clients)))
            }
            .width('100%').margin({ top: 20 }).borderRadius(26).backgroundColor(Palette.sheetCard).clip(true)
          }
          if (this.radio.view.settings !== null && this.radio.view.settings.contact !== null) {
            Heading(W.support)
            Row({ space: 12 }) {
              Text(this.radio.view.settings.contact.text.label)
                .fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.signal).textAlign(TextAlign.Center)
                .height(46).layoutWeight(1).borderRadius(23).backgroundColor(alpha(Palette.signal, 0.25))
                .onClick(() => {
                  const note = this.radio!.view!.settings!.contact!.text;
                  Platform.open(this.radio!.abilityContext(),
                    'sms:' + encodeURIComponent(note.to) + '?body=' + encodeURIComponent(note.body));
                })
              if (this.radio.view.settings.contact.whatsapp !== null) {
                Text(this.radio.view.settings.contact.whatsapp.label)
                  .fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.signal).textAlign(TextAlign.Center)
                  .height(46).layoutWeight(1).borderRadius(23).backgroundColor(alpha(Palette.signal, 0.25))
                  .onClick(() => Platform.open(this.radio!.abilityContext(), this.radio!.view!.settings!.contact!.whatsapp!.url))
              }
            }
            .width('100%').margin({ top: 20 }).padding(14).borderRadius(26).backgroundColor(Palette.sheetCard)
          }
          Column() {
            LinkRow(W.privacy, () => Platform.open(this.radio!.abilityContext(), W.privacyAt))
            RowRule()
            LinkRow(W.terms, () => Platform.open(this.radio!.abilityContext(), W.termsAt))
            RowRule()
            NavRow(W.acknowledgments, '', () => this.open(new Page(PageKind.Thanks)))
          }
          .width('100%').margin({ top: 48 }).borderRadius(26).backgroundColor(Palette.sheetCard).clip(true)
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding({ left: 16, right: 16, top: 8, bottom: 64 })
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.Top)
      .scrollBar(BarState.Off)
      // scrolls on under the home bar, its end lifted clear of it
      .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
    }
  }

  @Builder
  choicePage(headline: string, tools: boolean) {
    Scroll() {
      Column({ space: 16 }) {
        Text(headline).fontSize(26).fontFamily(Inter.bold).fontColor(Palette.ink).letterSpacing(-0.5).lineHeight(31)
        if (tools) {
          Text(W.toolsCheck).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
          ToolsPicker({ radio: this.radio, single: false })
        } else {
          ChoicePicker({ radio: this.radio, job: this.page().job, mode: ChoiceMode.Settings })
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 20, right: 20, top: 16, bottom: 16 })
    }
    .width('100%')
    .layoutWeight(1)
    .align(Alignment.Top)
  }

  build() {
    Stack() {
      Column() {
        // the bar: back on a page it opened, Done on the list; the page's name in the middle
        Stack() {
          if (this.page().kind != PageKind.List) {
            Row() {
              Stack() {
                Glyph($r('app.media.ic_arrow_back'), 22, Palette.ink)
              }
              .width(44)
              .height(44)
              .accessibilityText(W.back)
              .onClick(() => this.back())
            }
            .width('100%')
          }
          Text(title(this.page())).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ink)
          if (this.page().kind == PageKind.List) {
            Row() {
              Blank()
              Text('Done').fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.signal)
                .padding({ left: 18, right: 18, top: 9, bottom: 9 })
                .borderRadius(20)
                .backgroundColor(Palette.sheetCard)
                .onClick(() => this.closed())
            }
            .width('100%')
          }
        }
        .width('100%')
        .height(56)
        .padding({ left: 8, right: 8 })

        if (this.page().kind == PageKind.List) {
          this.list()
        } else if (this.page().kind == PageKind.Job) {
          this.choicePage(jobWords(this.page().job).headline, false)
        } else if (this.page().kind == PageKind.Tools) {
          this.choicePage(W.toolsHeadline, true)
        } else if (this.page().kind == PageKind.Brief) {
          BriefPage({ radio: this.radio }).layoutWeight(1)
        } else if (this.page().kind == PageKind.Invite) {
          Scroll() {
            Column() {
              JoinShow({ radio: this.radio, role: Role.Inviter, closable: true, closed: () => this.back() })
            }
            .padding(24)
          }
          .width('100%')
          .layoutWeight(1)
          .align(Alignment.Top)
        } else if (this.page().kind == PageKind.Clients) {
          ClientsPage({ radio: this.radio }).layoutWeight(1)
        } else if (this.page().kind == PageKind.NewAgents) {
          NewAgentsSettings({ radio: this.radio, view: this.radio!.view }).layoutWeight(1)
        } else if (this.page().kind == PageKind.Thanks) {
          Scroll() {
            Text(this.thanks()).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.soft)
              .padding({ left: 20, right: 20, top: 8, bottom: 8 })
          }
          .width('100%')
          .layoutWeight(1)
          .align(Alignment.Top)
        }
      }
      .width('100%')
      .height('100%')
      // a code to add a device was scanned from here: the adding is shown over the list until it is over
      if (this.radio !== null && this.radio.join !== null && this.page().kind != PageKind.Invite) {
        JoinPage({ radio: this.radio })
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor(Palette.sheet)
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
