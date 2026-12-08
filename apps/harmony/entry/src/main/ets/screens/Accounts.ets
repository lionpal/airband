// The accounts his agents run under, by computer and in it by coding tool (AccountsView.swift): how much of each is
// used, and a tap to move every session on that computer to another one. Signing in to a new account is done at the
// computer. With one computer its tools are listed here; with several, each computer is a row that opens its own
// page. Shown in Settings, and in a sheet over the chat from a line whose failure is the account's.
import { AccountLimit, AccountRow, ComputerAccounts, ToolAccounts, accountsByComputer } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { AccountsState, accounts, resetsWords, usedUp } from '../core/Accounts';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words } from '../core/Theme';
import { Glyph } from './Marks';
import { computerMark } from './ComputerPictures';

const COMMAND: string = 'airband accounts add';
/** How much of an allowance used is most of it, and nearly all of it. */
const MOST_USED: number = 0.75;
const NEARLY_ALL_USED: number = 0.9;

/** Green with room, amber when most of it is gone, red when nearly all. */
function usedColour(used: number): string {
  return used >= NEARLY_ALL_USED ? Palette.red : used >= MOST_USED ? Palette.ask : Palette.signal;
}

function computersOf(state: AccountsState): Array<ComputerAccounts> {
  return accountsByComputer(state.accounts);
}

/** A tool's accounts, the one in use first. */
function inUseFirst(rows: Array<AccountRow>): Array<AccountRow> {
  return rows.filter((r: AccountRow) => r.entry.live).concat(rows.filter((r: AccountRow) => !r.entry.live));
}

function rowKey(r: AccountRow, switching: string | null): string {
  return [r.station, r.entry.harness, r.entry.id, r.shown, r.entry.live ? 'l' : '', r.entry.problem ?? '',
    switching == r.station + '/' + r.entry.id ? 's' : '',
    r.entry.limits.map((l: AccountLimit) => l.name + Math.round(l.used * 100).toString() + (l.resetsAt ?? '')).join(',')]
    .join('|');
}

/** A group of rows, as Settings draws one. */
@ComponentV2
export struct Card {
  @BuilderParam content: () => void = this.nothing;

  @Builder
  nothing() {
  }

  build() {
    Column() {
      this.content()
    }
    .width('100%')
    .margin({ top: 20 })
    .borderRadius(26)
    .backgroundColor(Palette.sheetCard)
    .clip(true)
  }
}

@Builder
function Rule() {
  Divider().color(Palette.rule).strokeWidth(0.5).margin({ left: 18, right: 14 })
}

/** Ask every computer again now: a spinner while it is asked. */
@ComponentV2
export struct CheckAgain {
  @Param radio: Radio | null = null;
  @Local state: AccountsState = accounts;

  build() {
    Stack() {
      if (this.state.loading) {
        LoadingProgress().width(22).height(22).color(Palette.soft)
      } else {
        Glyph($r('app.media.ic_refresh'), 22, Palette.signal)
      }
    }
    .width(44)
    .height(44)
    .accessibilityText('Check again')
    .onClick(() => {
      if (!this.state.loading) {
        this.state.load(this.radio!, true);
      }
    })
  }
}

/** What went wrong with the last switch, and the wait for the first answer. */
@ComponentV2
struct AccountsTop {
  @Local state: AccountsState = accounts;

  build() {
    Column() {
      if (this.state.problem !== null) {
        Card() {
          Text(this.state.problem).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.red)
            .width('100%').padding({ left: 18, right: 18, top: 16, bottom: 16 })
        }
      }
      if (this.state.accounts.length == 0 && this.state.loading) {
        Card() {
          Text('Checking…').fontSize(17).fontFamily(Inter.regular).fontColor(Palette.soft)
            .width('100%').padding({ left: 18, right: 18, top: 16, bottom: 16 })
        }
      }
    }
    .width('100%')
  }
}

/** One account: its name, a check on the one in use, and under it each allowance and how much of it is used. */
@ComponentV2
struct AccountRowView {
  @Param r: AccountRow | null = null;
  @Param switching: boolean = false;

  build() {
    if (this.r !== null) {
      Column({ space: 8 }) {
        Row({ space: 8 }) {
          Text(this.r.shown).fontSize(17).fontFamily(this.r.entry.live ? Inter.semibold : Inter.regular)
            .fontColor(Palette.ink).maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis }).layoutWeight(1)
          if (this.switching) {
            LoadingProgress().width(20).height(20).color(Palette.soft)
          } else if (this.r.entry.live) {
            Glyph($r('app.media.ic_check'), 20, Palette.signal)
          }
        }
        .width('100%')
        if (this.r.entry.problem !== null) {
          Text(this.r.entry.problem).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.ask)
        }
        ForEach(this.r.entry.limits, (l: AccountLimit) => {
          Column({ space: 4 }) {
            Stack({ alignContent: Alignment.Start }) {
              Row().width('100%').height(5).borderRadius(2.5).backgroundColor(Palette.raised)
              Row().width((Math.min(1, Math.max(0, l.used)) * 100).toString() + '%').constraintSize({ minWidth: 6 })
                .height(5).borderRadius(2.5).backgroundColor(usedColour(l.used))
            }
            .width('100%')
            Text(l.name + ' ' + Math.round(l.used * 100).toString() + '%' +
              (l.resetsAt !== null ? ' · resets ' + resetsWords(l.resetsAt) : ''))
              .fontSize(13).fontFamily(Inter.regular).fontColor(Palette.soft)
          }
          .width('100%')
          .alignItems(HorizontalAlign.Start)
          .padding({ left: 14 })
        }, (l: AccountLimit) => l.name + Math.round(l.used * 100).toString() + (l.resetsAt ?? ''))
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 18, right: 18, top: 12, bottom: 12 })
      .accessibilityText(this.r.entry.live ? this.r.shown + ', in use' : 'Switch to ' + this.r.shown)
    }
  }
}

/** How he adds an account: the command to run on his computer, which he can copy. */
@ComponentV2
struct AddAccount {
  @Local copied: boolean = false;

  build() {
    Column() {
      Text('Add an account').fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.soft)
        .margin({ left: 18, top: 22 })
      Card() {
        Row({ space: 8 }) {
          Text(COMMAND).fontSize(16).fontFamily('monospace').fontColor(Palette.ink).layoutWeight(1)
          if (this.copied) {
            Glyph($r('app.media.ic_check'), 20, Palette.soft)
          } else {
            Glyph($r('app.media.ic_copy'), 20, Palette.soft)
          }
        }
        .width('100%')
        .constraintSize({ minHeight: 56 })
        .padding({ left: 18, right: 16 })
        .accessibilityText(this.copied ? 'Copied' : 'Copy ' + COMMAND)
        .onClick(() => {
          Platform.copy(COMMAND);
          this.copied = true;
        })
      }
      Text('Run it on your computer.').fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet)
        .margin({ left: 18, right: 18, top: 8 })
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
  }
}

/** One computer's tools, each a section under its name with its accounts in it, the one in use first; then the way to add one. */
@ComponentV2
struct ComputerAccountsSections {
  @Param radio: Radio | null = null;
  @Param station: string = '';
  @Local state: AccountsState = accounts;

  /** Read again from what was last read each time, so a switch shows at once. */
  computer(): ComputerAccounts | null {
    const c = computersOf(this.state).find((c: ComputerAccounts) => c.station == this.station);
    return c === undefined ? null : c;
  }

  /**
   * A switch moves every session on the computer at once: asked first, and warned when the account has nothing
   * left in one of its windows.
   */
  ask(c: ComputerAccounts, tool: ToolAccounts, r: AccountRow): void {
    if (r.entry.live || this.state.switching !== null) {
      return;
    }
    const limit = usedUp(r.entry);
    const message = limit === null ? '' : limit.resetsAt !== null ?
      'Its ' + limit.name + ' is used up until ' + resetsWords(limit.resetsAt) + '.' : 'Its ' + limit.name + ' is used up.';
    AlertDialog.show({
      title: 'Switch ' + c.name + '’s ' + tool.name + ' to ' + r.shown + '?',
      message: message,
      backgroundColor: Palette.card,
      primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => {} },
      secondaryButton: {
        value: 'Switch', fontColor: limit === null ? Palette.signal : Palette.red,
        action: () => this.state.use(this.radio!, r.station, r.entry)
      }
    });
  }

  build() {
    Column() {
      if (this.computer() !== null) {
        ForEach(this.computer()!.tools, (tool: ToolAccounts) => {
          Column() {
            Text(tool.name).fontSize(20).fontFamily(Inter.semibold).fontColor(Palette.ink).margin({ left: 18, top: 22 })
            Card() {
              ForEach(inUseFirst(tool.rows), (r: AccountRow, i: number) => {
                if (i > 0) {
                  Rule()
                }
                AccountRowView({ r: r, switching: this.state.switching == r.station + '/' + r.entry.id })
                  .onClick(() => this.ask(this.computer()!, tool, r))
              }, (r: AccountRow) => rowKey(r, this.state.switching))
            }
          }
          .width('100%')
          .alignItems(HorizontalAlign.Start)
        }, (tool: ToolAccounts) => tool.harness + tool.name + tool.rows.map((r) => rowKey(r, this.state.switching)).join(';'))
        if (this.computer()!.note !== null) {
          Card() {
            Text(this.computer()!.note).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.soft)
              .width('100%').padding({ left: 18, right: 18, top: 16, bottom: 16 })
          }
        }
      }
      if (!(this.state.accounts.length == 0 && this.state.loading)) {
        AddAccount()
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
  }
}

/** One computer's accounts, on a page of its own: when he has several. */
@ComponentV2
export struct ComputerAccountsPage {
  @Param radio: Radio | null = null;
  @Param station: string = '';

  build() {
    Scroll() {
      Column() {
        AccountsTop()
        ComputerAccountsSections({ radio: this.radio, station: this.station })
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 16, right: 16, top: 8, bottom: 64 })
    }
    .width('100%')
    .layoutWeight(1)
    .align(Alignment.Top)
    .scrollBar(BarState.Off)
    .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
  }
}

/** The accounts page: his computers to open, when he has several; else the only one's accounts. */
@ComponentV2
export struct AccountsPage {
  @Param radio: Radio | null = null;
  @Local state: AccountsState = accounts;
  /** He opened one computer's page: its id and name. */
  @Event opened: (station: string, name: string) => void = (station: string, name: string) => {};

  aboutToAppear(): void {
    this.state.load(this.radio!, false);
  }

  build() {
    Scroll() {
      Column() {
        AccountsTop()
        if (computersOf(this.state).length > 1) {
          Card() {
            ForEach(computersOf(this.state), (c: ComputerAccounts, i: number) => {
              if (i > 0) {
                Rule()
              }
              // drawn as the chat's headers draw a computer, at one width so the names line up
              Row({ space: 14 }) {
                Stack() {
                  Glyph(computerMark(this.radio!.view, c.station), 20, Palette.signal)
                }
                .width(30)
                Text(c.name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis }).layoutWeight(1)
                Glyph($r('app.media.ic_chevron_right'), 22, Palette.soft)
              }
              .width('100%')
              .constraintSize({ minHeight: 56 })
              .padding({ left: 14, right: 12 })
              .onClick(() => this.opened(c.station, c.name))
            }, (c: ComputerAccounts) => c.station + c.name)
          }
        } else if (computersOf(this.state).length == 1) {
          ComputerAccountsSections({ radio: this.radio, station: computersOf(this.state)[0].station })
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 16, right: 16, top: 8, bottom: 64 })
    }
    .width('100%')
    .layoutWeight(1)
    .align(Alignment.Top)
    .scrollBar(BarState.Off)
    .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
  }
}

/**
 * His accounts on one computer, from a line whose failure is the account's (`Radio.showAccounts`): a sheet with its
 * own pages, opened on that computer at once when he has several. Done closes it.
 */
@ComponentV2
export struct AccountsSheet {
  @Param radio: Radio | null = null;
  /** The computer to open on, when he has several. */
  @Param opening: string | null = null;
  @Event closed: () => void = () => {};
  @Local state: AccountsState = accounts;
  /** The computer whose page is open, by id, and its name; nothing on the list. */
  @Local station: string | null = null;
  @Local name: string = '';
  /** It opened on that computer once: going back to the list stays there. */
  private wentOnce: boolean = false;

  aboutToAppear(): void {
    this.state.load(this.radio!, false);
    this.openAtOnce();
  }

  @Monitor('state.accounts')
  read(): void {
    this.openAtOnce();
  }

  openAtOnce(): void {
    if (this.wentOnce || this.opening === null) {
      return;
    }
    const all = computersOf(this.state);
    const c = all.find((c: ComputerAccounts) => c.station == this.opening);
    if (all.length > 1 && c !== undefined) {
      this.wentOnce = true;
      this.station = c.station;
      this.name = c.name;
    }
  }

  build() {
    Column() {
      Stack() {
        Row() {
          if (this.station !== null) {
            Stack() {
              Glyph($r('app.media.ic_arrow_back'), 22, Palette.ink)
            }
            .width(44)
            .height(44)
            .accessibilityText(Words.settings.back)
            .onClick(() => {
              this.station = null;
            })
          } else {
            Text('Done').fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.signal)
              .padding({ left: 18, right: 18, top: 9, bottom: 9 })
              .borderRadius(20)
              .backgroundColor(Palette.sheetCard)
              .onClick(() => this.closed())
          }
          Blank()
          CheckAgain({ radio: this.radio })
        }
        .width('100%')
        Text(this.station !== null ? this.name : Words.settings.accounts)
          .fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis }).constraintSize({ maxWidth: '60%' })
      }
      .width('100%')
      .height(56)
      .padding({ left: 8, right: 8 })
      if (this.station !== null) {
        ComputerAccountsPage({ radio: this.radio, station: this.station })
      } else {
        AccountsPage({
          radio: this.radio, opened: (station: string, name: string) => {
            this.station = station;
            this.name = name;
          }
        })
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor(Palette.sheet)
  }
}
