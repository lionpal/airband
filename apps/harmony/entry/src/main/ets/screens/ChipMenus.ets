// The menus on the chips at the top (AgentMenu.swift, TeamMenu.swift): the chip of the team or agent he is looking
// at opens its menu, drawn from the core's `DeskTeamMenu` and `DeskAgentMenu`, which decide what is in it, what can
// be picked and what asks him first. Where the iPhone opens a menu within the menu (Move to, Colour, a setting), it
// opens here in place, under its own row. With them, what takes the bar's place in the chat of an agent he hid or
// put away, and keeping the chip he is on in view.
import {
  DeskAgentMenu, DeskAgentWords, DeskComputer, DeskMember, DeskMenuItem, DeskMenuItem_Archive, DeskMenuItem_End,
  DeskMenuItem_GiveBack, DeskMenuItem_Hide, DeskMenuItem_Move, DeskMenuItem_Pin, DeskMenuItem_Rename,
  DeskMenuItem_CreateAgent, DeskMenuItem_Setting, DeskMenuItem_Show, DeskMenuItem_Stop, DeskMenuItem_TakeOver, DeskMenuItem_Unarchive,
  DeskMenuItem_Unpin, DeskRoom, DeskSetting, DeskSettingChoice, DeskTeamColour, DeskTeamMenu, DeskTeamMenuItem,
  DeskTeamMenuItem_Colour, DeskTeamMenuItem_NewAgent, DeskTeamMenuItem_Rename, DeskTeamPick_New, DeskTeamPick_Room,
  DeskView, NoteLevel, agentWords, teamName
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter } from '../core/Theme';
import { Glyph } from './Marks';
import { askMoveToComputer, askTakeOver, giveBack } from './TakeOver';

/** The core's words for the menus, read once. */
const words: DeskAgentWords = agentWords();

/** What each team colour is called, in the order the phone hands them out (Badges.swift `TeamColours.names`). */
const colourNames: Array<string> = ['Blue', 'Orange', 'Violet', 'Magenta', 'Amber', 'Green'];

function colourName(place: number): string {
  return colourNames[place % colourNames.length];
}

/** What a name is asked for: a team renamed, an agent renamed, or a new team to move an agent to. */
enum Naming {
  Team,
  Agent,
  NewTeam
}

@ObservedV2
class NameAsk {
  @Trace name: string;
  kind: Naming;
  id: string;
  was: string;
  title: string;
  line: string;
  button: string;

  constructor(kind: Naming, id: string, name: string, title: string, line: string, button: string) {
    this.kind = kind;
    this.id = id;
    this.name = name;
    this.was = name;
    this.title = title;
    this.line = line;
    this.button = button;
  }
}

/** Do what he named: rename a team or an agent, or move an agent to a new team of that name. */
function named(radio: Radio, ask: NameAsk): void {
  const typed = ask.name.trim();
  if (ask.kind == Naming.Team) {
    // what the computer will call it, by the core's rule: the one place a team's name is cleaned
    const name = teamName(typed);
    if (name.length > 0 && name != ask.was) {
      radio.call('It was not renamed.', radio.desk.renameTeamAsync(ask.id, name).then(() => {}));
    }
  } else if (ask.kind == Naming.Agent) {
    if (typed.length > 0 && typed != ask.was) {
      radio.call('It was not renamed.', radio.desk.renameAgentAsync(ask.id, typed).then(() => {}));
    }
  } else if (teamName(typed).length > 0) {
    radio.call('It did not move.', radio.desk.moveAgentAsync(ask.id, new DeskTeamPick_New(typed)));
  }
}

/** The box a name is typed in, in a sheet from the bottom: its title, what the name does, and the button. */
@ComponentV2
struct NameSheet {
  @Param ask: NameAsk | null = null;
  @Event done: () => void = () => {};

  build() {
    if (this.ask !== null) {
      Column({ space: 14 }) {
        Text(this.ask.title).fontSize(20).fontFamily(Inter.semibold).fontColor(Palette.ink)
        Text(this.ask.line).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
        TextInput({ text: this.ask.name, placeholder: words.name })
          .fontFamily(Inter.regular)
          .fontSize(17)
          .fontColor(Palette.ink)
          .placeholderColor(Palette.quiet)
          .caretColor(Palette.signal)
          .backgroundColor(Palette.field)
          .borderRadius(12)
          .height(48)
          .defaultFocus(true)
          .selectAll(true)
          .onChange((t: string) => {
            if (this.ask !== null) {
              this.ask.name = t;
            }
          })
          .onSubmit(() => this.done())
        Text(this.ask.button)
          .fontSize(17)
          .fontFamily(Inter.semibold)
          .fontColor(Palette.ground)
          .textAlign(TextAlign.Center)
          .width('100%')
          .height(50)
          .borderRadius(14)
          .backgroundColor(Palette.ink)
          .onClick(() => this.done())
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 20, right: 20, top: 24, bottom: 24 })
    }
  }
}

@Builder
function noLook() {
}

/** One team colour in the menu: its swatch and its name, with a tick on the one it has. */
@Builder
function swatch(c: DeskTeamColour) {
  Row({ space: 10 }) {
    Row().width(16).height(16).borderRadius(8).backgroundColor(Palette.team(c.place))
    Text(colourName(c.place)).fontSize(16).fontFamily(Inter.regular).fontColor(Palette.ink).layoutWeight(1)
    if (c.chosen) {
      Glyph($r('app.media.ic_check'), 18, Palette.ink)
    }
  }
  .width('100%')
  .height(44)
  .padding({ left: 16, right: 16 })
}

/**
 * The team he is looking at: its chip (`look`) opens Rename, its colour and a new agent in it, as the core builds
 * the menu; the words are the core's.
 */
@ComponentV2
export struct TeamMenuButton {
  @Param radio: Radio | null = null;
  @Param menu: DeskTeamMenu | null = null;
  @Param team: DeskRoom | null = null;
  /** The chip's id in the row, to bring it into view. */
  @Param chip: string = '';
  @BuilderParam look: () => void = noLook;
  @Local naming: NameAsk | null = null;

  rename(): void {
    const ask = this.naming;
    this.naming = null;
    if (ask !== null) {
      named(this.radio!, ask);
    }
  }

  @Builder
  colours(item: DeskTeamMenuItem_Colour) {
    Menu() {
      ForEach(item.choices, (c: DeskTeamColour) => {
        MenuItem(swatch(c))
          .onClick(() => {
            const r = this.radio!;
            r.call('Its color did not change.', r.desk.recolourTeamAsync(this.menu!.room, c.place));
          })
      }, (c: DeskTeamColour) => c.place.toString() + (c.chosen ? 'c' : ''))
    }
  }

  @Builder
  items() {
    Menu() {
      if (this.menu !== null && this.team !== null) {
        ForEach(this.menu.items, (item: DeskTeamMenuItem) => {
          if (item instanceof DeskTeamMenuItem_Rename) {
            MenuItem({ startIcon: $r('app.media.ic_edit'), content: words.renameTeam })
              .onClick(() => {
                this.naming = new NameAsk(Naming.Team, this.menu!.room, this.team!.name, words.renameTeam,
                  words.renameTeamLine, words.rename);
              })
          } else if (item instanceof DeskTeamMenuItem_Colour) {
            MenuItem({
              startIcon: $r('app.media.ic_palette'), content: words.colour,
              builder: (): void => this.colours(item as DeskTeamMenuItem_Colour)
            })
          } else if (item instanceof DeskTeamMenuItem_NewAgent) {
            // as the team's own + does: a new agent where the team's others run
            MenuItem({ startIcon: $r('app.media.ic_add'), content: words.newAgent })
              .onClick(() => this.radio!.askNewAgent(this.menu!.room))
          }
        })
      }
    }
    .subMenuExpandingMode(SubMenuExpandingMode.EMBEDDED_EXPAND)
  }

  @Builder
  nameSheet() {
    NameSheet({ ask: this.naming, done: () => this.rename() })
  }

  build() {
    Stack() {
      this.look()
    }
    .id(this.chip)
    // the chip only shows: a tap on it opens the menu
    .hitTestBehavior(HitTestMode.Block)
    .accessibilityText(this.team === null ? '' : this.team.name)
    .bindMenu(this.items())
    .bindSheet(this.naming !== null, this.nameSheet(), {
      height: SheetSize.FIT_CONTENT,
      backgroundColor: Palette.sheet,
      showClose: true,
      onDisappear: () => {
        this.naming = null;
      }
    })
  }
}

/**
 * The agent he is looking at: its chip (`look`) opens Stop, its settings, Rename, Move to, Take over, Give back,
 * Pin, Archive, Hide and End, as the core lists them.
 */
@ComponentV2
export struct AgentMenuButton {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Param menu: DeskAgentMenu | null = null;
  /** The chip's id in the row, to bring it into view. */
  @Param chip: string = '';
  @BuilderParam look: () => void = noLook;
  @Local naming: NameAsk | null = null;

  agent(): DeskMember | null {
    const m = this.radio!.member(this.menu!.agent);
    return m === null ? null : m.agent;
  }

  callsign(): string {
    const a = this.agent();
    return a?.callsign ?? this.view?.hidden.find(row => row.id === this.menu?.agent)?.callsign ?? '';
  }

  rename(): void {
    const ask = this.naming;
    this.naming = null;
    if (ask !== null) {
      named(this.radio!, ask);
    }
  }

  /** A choice of one of its settings: asked first when the core says so, then set. */
  choose(s: DeskSetting, c: DeskSettingChoice): void {
    const r = this.radio!;
    const agent = this.menu!.agent;
    const ask = c.asksFirst;
    if (ask === null) {
      r.call('It was not changed.', r.desk.setSettingAsync(agent, s.id, c.id, false));
      return;
    }
    AlertDialog.show({
      title: ask.title,
      message: '',
      backgroundColor: Palette.card,
      autoCancel: false,
      primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => {} },
      secondaryButton: {
        value: ask.yes, fontColor: Palette.ink,
        action: () => r.call('It was not changed.', r.desk.setSettingAsync(agent, s.id, c.id, true))
      }
    });
  }

  end(): void {
    const menu = this.menu;
    if (menu === null) {
      return;
    }
    const r = this.radio!;
    AlertDialog.show({
      title: 'End ' + this.callsign() + '?',
      message: '',
      backgroundColor: Palette.card,
      autoCancel: false,
      primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => {} },
      secondaryButton: {
        value: 'End', fontColor: Palette.red,
        action: () => r.work(r.desk.endAgentAsync(menu.agent), (wrong: string | null) => {
          if (wrong !== null) {
            r.tell(wrong, NoteLevel.Error);
            return;
          }
          // it is gone: back to its team
          const v = r.view;
          if (v !== null && v.focus.agent == menu.agent) {
            r.look(v.focus.room, null);
          }
        })
      }
    });
  }

  @Builder
  settingMenu(s: DeskSetting) {
    Menu() {
      ForEach(s.choices, (c: DeskSettingChoice) => {
        MenuItem({ content: c.name })
          .selected(c.chosen)
          .selectIcon(true)
          .enabled(s.editable && !c.chosen)
          .onClick(() => this.choose(s, c))
      }, (c: DeskSettingChoice) => c.id + (c.chosen ? 'c' : ''))
      if (s.note !== null) {
        MenuItem({ content: s.note }).enabled(false)
      }
    }
  }

  @Builder
  moveMenu() {
    Menu() {
      if (this.agent() !== null && this.view !== null) {
        ForEach(this.view.rooms.filter((o) => this.agent()!.moveTo.includes(o.id)), (o: DeskRoom) => {
          MenuItem({ content: o.name })
            .onClick(() => {
              const r = this.radio!;
              r.call('It did not move.', r.desk.moveAgentAsync(this.menu!.agent, new DeskTeamPick_Room(o.id)));
            })
        }, (o: DeskRoom) => o.id)
        MenuItem({ startIcon: $r('app.media.ic_add'), content: words.newTeam })
          .onClick(() => {
            this.naming = new NameAsk(Naming.NewTeam, this.menu!.agent, '', words.newTeam,
              this.callsign() + ' moves to it.', 'Move');
          })
        // its whole session to another of his computers: asked first, with its work or without
        if (this.agent()!.moveToComputers.length > 0) {
          MenuItemGroup({ header: 'To another computer' }) {
            ForEach(this.agent()!.moveToComputers, (c: DeskComputer) => {
              MenuItem({ startIcon: $r('app.media.ic_computer'), content: c.name })
                .onClick(() => askMoveToComputer(this.radio!, this.agent()!, c))
            }, (c: DeskComputer) => c.id + c.name)
          }
        }
        // why it cannot go anywhere else, in the core's words
        if (this.agent()!.cannotMove.length > 0) {
          MenuItem({ content: this.agent()!.cannotMove }).enabled(false)
        }
      }
    }
  }

  @Builder
  items() {
    Menu() {
      if (this.menu !== null) {
        ForEach(this.menu.items, (item: DeskMenuItem) => {
          if (item instanceof DeskMenuItem_Stop) {
            MenuItem({ startIcon: $r('app.media.ic_stop'), content: 'Stop…' })
              .onClick(() => {
                // the core puts the question (`view.stopping`), which is asked over everything
                this.radio!.desk.askStop(this.menu!.agent);
                this.radio!.refresh();
              })
          } else if (item instanceof DeskMenuItem_CreateAgent) {
            MenuItem({ startIcon: $r('app.media.ic_star_outline'), content: 'Create agent' })
              .onClick(() => {
                const radio = this.radio!;
                radio.desk.createAgentFromAsync(this.menu!.agent).then((chat: string | null) => {
                  radio.look(null, chat);
                  if (chat === null) radio.tell('Open Agent Builder’s first message to continue.', NoteLevel.Warning);
                }).catch((e: Error) => radio.call('Agent Builder did not start.', Promise.reject(e)));
              })
          } else if (item instanceof DeskMenuItem_Setting) {
            MenuItem({
              startIcon: $r('app.media.ic_tune'),
              content: (item as DeskMenuItem_Setting).setting.name + ' · ' + (item as DeskMenuItem_Setting).setting.now,
              builder: (): void => this.settingMenu((item as DeskMenuItem_Setting).setting)
            })
          } else if (item instanceof DeskMenuItem_Rename) {
            MenuItem({ startIcon: $r('app.media.ic_edit'), content: 'Rename' })
              .onClick(() => {
                this.naming = new NameAsk(Naming.Agent, this.menu!.agent, this.callsign(), 'Rename agent',
                  'Say this name to talk to it.', 'Rename');
              })
          } else if (item instanceof DeskMenuItem_Move) {
            MenuItem({ startIcon: $r('app.media.ic_move'), content: 'Move to', builder: (): void => this.moveMenu() })
          } else if (item instanceof DeskMenuItem_TakeOver) {
            MenuItem({ startIcon: $r('app.media.ic_take_over'), content: 'Take over' })
              .onClick(() => {
                const a = this.agent();
                if (a !== null) {
                  askTakeOver(this.radio!, a);
                }
              })
          } else if (item instanceof DeskMenuItem_GiveBack) {
            MenuItem({ startIcon: $r('app.media.ic_give_back'), content: 'Give back to the terminal' })
              .onClick(() => giveBack(this.radio!, this.menu!.agent))
          } else if (item instanceof DeskMenuItem_Pin) {
            MenuItem({ startIcon: $r('app.media.ic_pin'), content: 'Pin' })
              .onClick(() => this.radio!.call('It was not pinned.', this.radio!.desk.pinAsync(this.menu!.agent)))
          } else if (item instanceof DeskMenuItem_Unpin) {
            MenuItem({ startIcon: $r('app.media.ic_pin'), content: 'Unpin' })
              .onClick(() => this.radio!.call('It was not unpinned.', this.radio!.desk.unpinAsync(this.menu!.agent)))
          } else if (item instanceof DeskMenuItem_Archive) {
            MenuItem({ startIcon: $r('app.media.ic_archive'), content: 'Archive' })
              .onClick(() => archive(this.radio!, this.menu!.agent, true))
          } else if (item instanceof DeskMenuItem_Unarchive) {
            MenuItem({ startIcon: $r('app.media.ic_unarchive'), content: 'Unarchive' })
              .onClick(() => archive(this.radio!, this.menu!.agent, false))
          } else if (item instanceof DeskMenuItem_Hide) {
            MenuItem({ startIcon: $r('app.media.ic_visibility_off'), content: 'Hide' })
              .onClick(() => hide(this.radio!, this.menu!.agent, true))
          } else if (item instanceof DeskMenuItem_Show) {
            MenuItem({ startIcon: $r('app.media.ic_visibility'), content: 'Show' })
              .onClick(() => hide(this.radio!, this.menu!.agent, false))
          } else if (item instanceof DeskMenuItem_End) {
            MenuItem({ startIcon: $r('app.media.ic_end'), content: 'End…' })
              .contentFontColor(Palette.red)
              .onClick(() => this.end())
          }
        })
      }
    }
    .subMenuExpandingMode(SubMenuExpandingMode.EMBEDDED_EXPAND)
  }

  @Builder
  nameSheet() {
    NameSheet({ ask: this.naming, done: () => this.rename() })
  }

  build() {
    Stack() {
      this.look()
    }
    .id(this.chip)
    // the chip only shows: a tap on it opens the menu
    .hitTestBehavior(HitTestMode.Block)
    .accessibilityText(this.callsign())
    .accessibilityDescription('Its menu')
    .bindMenu(this.items())
    .bindSheet(this.naming !== null, this.nameSheet(), {
      height: SheetSize.FIT_CONTENT,
      backgroundColor: Palette.sheet,
      showClose: true,
      onDisappear: () => {
        this.naming = null;
      }
    })
  }
}

/** Put an agent away, or bring it back. */
function archive(radio: Radio, agent: string, archived: boolean): void {
  radio.call(archived ? 'It was not archived.' : 'It was not brought back.', radio.desk.archiveAgentAsync(agent, archived));
}

/** Stop following an agent, or follow it again. It is never ended: it runs on. */
function hide(radio: Radio, agent: string, hidden: boolean): void {
  radio.call(hidden ? 'It was not hidden.' : 'It was not shown again.', radio.desk.hideAgentAsync(agent, hidden));
}

/** The agent in view is one he hid or put away: the bar gives way to the way to bring it back (`PutAwayFoot`). */
export function putAway(v: DeskView | null): boolean {
  return v !== null && v.agentMenu !== null && (v.agentMenu.hidden || v.agentMenu.archived);
}

/**
 * Where the box he types in would be, in the chat of an agent he hid or put away (AgentMenu.swift `HiddenFoot`,
 * `ArchivedFoot`): the way to follow it again, or to bring it back.
 */
@ComponentV2
export struct PutAwayFoot {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;

  build() {
    if (this.view !== null && this.view.agentMenu !== null) {
      Row({ space: 8 }) {
        if (this.view.agentMenu.hidden) {
          Glyph($r('app.media.ic_visibility'), 20, Palette.ground)
          Text('Show').fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ground)
        } else {
          Glyph($r('app.media.ic_unarchive'), 20, Palette.ground)
          Text('Unarchive').fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ground)
        }
      }
      .height(48)
      .padding({ left: 22, right: 22 })
      .margin({ top: 12, bottom: 12 })
      .borderRadius(15)
      .backgroundColor(Palette.ink)
      .onClick(() => {
        const m = this.view!.agentMenu!;
        if (m.hidden) {
          hide(this.radio!, m.agent, false);
        } else {
          archive(this.radio!, m.agent, false);
        }
      })
    }
  }
}

/**
 * Bring the chip he is on to the middle of the row, however he got there: `chip` is its id, `row` the id of the row
 * of chips inside the scroll, `scroll` the scroll's own.
 */
export function scrollToChip(ui: UIContext, scroller: Scroller, scroll: string, row: string, chip: string): void {
  try {
    const utils = ui.getComponentUtils();
    const c = utils.getRectangleById(chip);
    const r = utils.getRectangleById(row);
    const s = utils.getRectangleById(scroll);
    const x = px2vp(c.windowOffset.x - r.windowOffset.x) + px2vp(c.size.width) / 2 - px2vp(s.size.width) / 2;
    scroller.scrollTo({ xOffset: Math.max(0, x), yOffset: 0, animation: { duration: 200, curve: Curve.EaseOut } });
  } catch (e) {
    // not laid out yet: it stays where it is
  }
}
