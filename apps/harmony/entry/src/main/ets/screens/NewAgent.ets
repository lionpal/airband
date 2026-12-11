// The New chat card (NewAgent.swift): which computer and which coding tool, each a card two to a row picked with
// a tap (a tool's card says the account it uses there), then the folder it works in and its settings, each a row
// that slides to its choices. Opened from a team, everything starts as that team has it; nothing starts
// until he presses Start, and then the card waits for the agent and opens its chat. Shown in a sheet over the chat
// (pages/Index.ets) while `Radio.newAgentAsk` is set.
import {
  CodingTool, DeskChatStart, DeskFolder, DeskFolders, DeskMember, DeskRecent, DeskRoom, DeskSetting, DeskSettingChoice, DeskView, RadioException,
  errorWords, teamName
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { NewAgentAsk, Step, StepKind } from '../core/NewAgentAsk';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { Glyph } from './Marks';
import { ToolMark } from './Choices';
import { preferences } from '@kit.ArkData';

/** How many recent folders are offered. */
const RECENT_SHOWN: number = 8;
/** The coding tool he started his last new agent with, by id, kept on the phone. */
const LAST_TOOL: string = 'newAgent.tool';
/** The coding tool and account he started his last new chat with ([`DeskChatStart.id`]), kept on the phone. */
const LAST_START: string = 'newChat.start';

/** Where the agent is to work. */
export class Place {
  folder: string;
  shown: string;
  /** The folder's own name, as the computer listed it; nothing when it was never listed inside another. */
  called: string | null;
  /** A new folder is made inside it, called as the team is. */
  make: boolean;
  /** A team works there already: the agent joins it, and its name is not his to change here. */
  team: boolean;
  /** The team's name, as the computer has it or would give it there. Empty for a new folder: he names it. */
  name: string;

  constructor(folder: string, shown: string, make: boolean, team: boolean, name: string, called: string | null) {
    this.folder = folder;
    this.shown = shown;
    this.make = make;
    this.team = team;
    this.name = name;
    this.called = called;
  }
}

/** Started: the team it was started in, by room id, and every agent there was before, by id. */
class Waiting {
  room: string;
  before: Set<string>;

  constructor(room: string, before: Set<string>) {
    this.room = room;
    this.before = before;
  }
}

/** What a mark a choice carries: a computer, a coding tool's, or none. */
enum Mark {
  None,
  Computer,
  Tool
}

/** One of a few things to pick, with its mark. */
class Choice {
  id: string;
  name: string;
  mark: Mark;
  /** The coding tool whose mark it carries, when it is not the choice's own id. */
  tool: string;
  /** A line under the name: the account a tool uses there; `dim` when it says there is none. */
  detail: string;
  dim: boolean;
  /** Who makes the tool. */
  maker: string;

  constructor(id: string, name: string, mark: Mark, tool: string = '', detail: string = '', dim: boolean = false,
    maker: string = '') {
    this.id = id;
    this.name = name;
    this.mark = mark;
    this.tool = tool.length > 0 ? tool : id;
    this.detail = detail;
    this.dim = dim;
    this.maker = maker;
  }
}

/** A choice as a card, as on the iPhone (NewAgent.swift `PickTile`): its mark on top, then its words; ringed when chosen. */
@ComponentV2
struct PickTile {
  @Param choice: Choice | null = null;
  @Param chosen: boolean = false;
  @Event tapped: () => void = () => {};

  build() {
    Column({ space: 3 }) {
      if (this.choice!.mark == Mark.Computer) {
        Glyph($r('app.media.ic_computer'), 24, Palette.ink)
      } else if (this.choice!.mark == Mark.Tool) {
        ToolMark(this.choice!.tool, 24)
      }
      Text(this.choice!.name).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(2)
        .textOverflow({ overflow: TextOverflow.Ellipsis }).margin({ top: 4 })
      if (this.choice!.detail.length > 0) {
        Text(this.choice!.detail).fontSize(13).fontFamily(Inter.regular)
          .fontColor(this.choice!.dim ? Palette.quiet : Palette.soft).maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      if (this.choice!.maker.length > 0) {
        Text(this.choice!.maker).fontSize(12).fontFamily(Inter.regular).fontColor(Palette.quiet).maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
    }
    .alignItems(HorizontalAlign.Start)
    .layoutWeight(1)
    .constraintSize({ minHeight: 72 })
    .padding(12)
    .borderRadius(14)
    .backgroundColor(Palette.card)
    .border({ width: this.chosen ? 2 : 0, color: Palette.signal })
    .accessibilityText(this.choice!.name)
    .onClick(() => this.tapped())
  }
}

/** Choices as cards two to a row: a tap picks one at once, with no page to go to. */
@ComponentV2
struct PickTiles {
  @Param all: Array<Choice> = [];
  @Param chosen: string = '';
  @Event picked: (id: string) => void = () => {};

  pairs(): Array<Array<Choice>> {
    const out: Array<Array<Choice>> = [];
    for (let i = 0; i < this.all.length; i += 2) {
      out.push(this.all.slice(i, i + 2));
    }
    return out;
  }

  build() {
    Column({ space: 10 }) {
      ForEach(this.pairs(), (pair: Array<Choice>) => {
        Row({ space: 10 }) {
          ForEach(pair, (c: Choice) => {
            PickTile({ choice: c, chosen: c.id == this.chosen, tapped: () => this.picked(c.id) })
          }, (c: Choice) => c.id + c.name + c.detail + (c.id == this.chosen ? '*' : ''))
          if (pair.length == 1) {
            Blank().layoutWeight(1)
          }
        }
        .width('100%')
        .alignItems(VerticalAlign.Top)
      }, (pair: Array<Choice>) => pair.map((c) => c.id + c.detail + (c.id == this.chosen ? '*' : '')).join('|'))
    }
    .width('100%')
  }
}

/** What a part of the card picks, over its cards, with a spinner while they are being found. */
@Builder
function Heading(text: string, loading: boolean) {
  Row({ space: 8 }) {
    Text(text).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.quiet)
    if (loading) {
      LoadingProgress().width(16).height(16).color(Palette.quiet)
    }
  }
  .padding({ left: 6 })
}

function wrongWords(e: Error, fallback: string): string {
  return e instanceof RadioException ? errorWords((e as RadioException).error) : fallback;
}

@Builder
function Rule() {
  Divider().color(Palette.raised).strokeWidth(1).margin({ left: 16 })
}

/** A row that slides to its choices: what it is, and what is chosen (or a spinner while it is being found). */
@ComponentV2
struct LinkRow {
  @Param title: string = '';
  @Param value: string | null = null;
  @Param loading: boolean = false;
  @Event tapped: () => void = () => {};

  build() {
    Row({ space: 12 }) {
      Text(this.title).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
      if (this.loading) {
        Blank()
        LoadingProgress().width(18).height(18).color(Palette.quiet)
      } else {
        Text(this.value ?? 'Choose').fontSize(17).fontFamily(Inter.regular)
          .fontColor(this.value === null ? Palette.quiet : Palette.soft)
          .maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis }).ellipsisMode(EllipsisMode.START)
          .textAlign(TextAlign.End).layoutWeight(1)
      }
      Glyph($r('app.media.ic_chevron_right'), 20, Palette.dim)
    }
    .width('100%')
    .constraintSize({ minHeight: 50 })
    .padding({ left: 16, right: 10 })
    .onClick(() => this.tapped())
  }
}

/** One choice on a page of them, the chosen one checked. */
@ComponentV2
struct ChoiceRow {
  @Param choice: Choice | null = null;
  @Param chosen: boolean = false;
  @Event tapped: () => void = () => {};

  build() {
    Row({ space: 12 }) {
      if (this.choice!.mark == Mark.Computer) {
        Glyph($r('app.media.ic_computer'), 22, Palette.soft)
      } else if (this.choice!.mark == Mark.Tool) {
        ToolMark(this.choice!.id, 20)
      }
      Text(this.choice!.name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis }).layoutWeight(1)
      if (this.chosen) {
        Glyph($r('app.media.ic_check'), 18, Palette.signal)
      }
    }
    .width('100%')
    .constraintSize({ minHeight: 50 })
    .padding({ left: 16, right: 16 })
    .onClick(() => this.tapped())
  }
}

/** A folder to pick: its name as he reads it, cut at the front, and a tick on the chosen one. */
@ComponentV2
struct FolderRow {
  @Param title: string = '';
  @Param chosen: boolean = false;
  @Event tapped: () => void = () => {};

  build() {
    Row({ space: 12 }) {
      Glyph($r('app.media.ic_folder'), 20, Palette.quiet)
      Text(this.title).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis }).ellipsisMode(EllipsisMode.START).layoutWeight(1)
      if (this.chosen) {
        Glyph($r('app.media.ic_check'), 18, Palette.signal)
      }
    }
    .width('100%')
    .constraintSize({ minHeight: 50 })
    .padding({ left: 16, right: 16 })
    .onClick(() => this.tapped())
  }
}

/** A page of choices, the chosen one checked: a tap picks it. */
@ComponentV2
struct ChoicesPage {
  @Param all: Array<Choice> = [];
  @Param chosen: string = '';
  @Event picked: (id: string) => void = () => {};

  build() {
    Scroll() {
      Column() {
        ForEach(this.all, (c: Choice, i: number) => {
          if (i > 0) {
            Rule()
          }
          ChoiceRow({ choice: c, chosen: c.id == this.chosen, tapped: () => this.picked(c.id) })
        }, (c: Choice) => c.id + c.name + (c.id == this.chosen ? '*' : ''))
      }
      .width('100%')
      .borderRadius(14)
      .backgroundColor(Palette.card)
      .clip(true)
    }
    .width('100%')
    .layoutWeight(1)
    .align(Alignment.Top)
    .padding({ left: 16, right: 16, top: 8 })
    .scrollBar(BarState.Off)
  }
}

/**
 * Walk a computer's folders to the one an agent should work in (NewAgent.swift `FolderWalk`). It starts at his home
 * folder and goes up from there to the top of the disk, and into other disks.
 */
@ComponentV2
struct FolderWalk {
  @Param radio: Radio | null = null;
  @Param computer: string = '';
  @Event use: (place: Place) => void = () => {};
  @Local here: DeskFolders | null = null;
  @Local makeNew: boolean = false;
  @Local loading: boolean = false;
  @Local wrong: string | null = null;
  /** Each folder's own name by its path, as the listings it was inside gave it. */
  private named: Map<string, string> = new Map<string, string>();

  aboutToAppear(): void {
    this.open('');
  }

  open(path: string): void {
    this.loading = true;
    this.wrong = null;
    this.radio!.desk.foldersAsync(this.computer, path).then((found: DeskFolders) => {
      this.loading = false;
      this.here = found;
      found.folders.forEach((f) => this.named.set(f.path, f.name));
    }).catch((e: Error) => {
      this.loading = false;
      this.wrong = wrongWords(e, 'Couldn’t read the folders.');
    });
  }

  take(): void {
    const here = this.here;
    if (here === null) {
      return;
    }
    const called = this.named.get(here.path);
    this.use(new Place(here.path, here.shown, this.makeNew, here.hasTeam && !this.makeNew, this.makeNew ? '' : here.team,
      called === undefined ? null : called));
  }

  build() {
    Column() {
      Scroll() {
        Column({ space: 14 }) {
          Text(this.here !== null ? this.here.shown : ' ').fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
            .maxLines(2).textOverflow({ overflow: TextOverflow.Ellipsis }).ellipsisMode(EllipsisMode.START)
          Column() {
            if (this.here !== null) {
              if (this.here.up !== null) {
                Row({ space: 12 }) {
                  Glyph($r('app.media.ic_arrow_up'), 20, Palette.soft)
                  Text('Up').fontSize(16).fontFamily(Inter.regular).fontColor(Palette.soft)
                }
                .width('100%')
                .constraintSize({ minHeight: 48 })
                .padding({ left: 14, right: 14 })
                .onClick(() => this.open(this.here!.up!))
              }
              ForEach(this.here.folders, (f: DeskFolder) => {
                Divider().color(Palette.raised).strokeWidth(1)
                Row({ space: 12 }) {
                  Glyph($r('app.media.ic_folder'), 20, Palette.quiet)
                  Text(f.name).fontSize(16).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
                    .textOverflow({ overflow: TextOverflow.Ellipsis }).layoutWeight(1)
                  Glyph($r('app.media.ic_chevron_right'), 18, Palette.dim)
                }
                .width('100%')
                .constraintSize({ minHeight: 48 })
                .padding({ left: 14, right: 14 })
                .onClick(() => this.open(f.path))
              }, (f: DeskFolder) => f.path)
              if (this.here.folders.length == 0) {
                Divider().color(Palette.raised).strokeWidth(1)
                Text('No folders inside this one').fontSize(15).fontFamily(Inter.regular).fontColor(Palette.quiet)
                  .width('100%').constraintSize({ minHeight: 48 }).padding({ left: 14, right: 14 })
              }
            } else if (this.loading) {
              LoadingProgress().width(28).height(28).color(Palette.quiet).margin({ top: 34, bottom: 34 })
            }
          }
          .width('100%')
          .borderRadius(14)
          .backgroundColor(Palette.card)
          .clip(true)
          Row() {
            Text('Make a new folder here').fontSize(16).fontFamily(Inter.regular).fontColor(Palette.ink).layoutWeight(1)
            Toggle({ type: ToggleType.Switch, isOn: this.makeNew })
              .selectedColor(Palette.signal)
              .switchPointColor('#FFFFFF')
              .onChange((on: boolean) => {
                this.makeNew = on;
              })
          }
          .width('100%')
          .constraintSize({ minHeight: 52 })
          .padding({ left: 14, right: 10 })
          .borderRadius(14)
          .backgroundColor(Palette.card)
          if (this.wrong !== null) {
            Text(this.wrong).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.red)
          }
        }
        .width('100%')
        .constraintSize({ maxWidth: 560 })
        .alignItems(HorizontalAlign.Start)
        .padding({ left: 20, right: 20, top: 8, bottom: 20 })
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.Top)
      .scrollBar(BarState.Off)
      // the folder he walked to, or a new one inside it
      Text(this.makeNew ? 'New folder in ' + (this.here !== null ? this.here.shown : '') :
        'Use ' + (this.here !== null ? this.here.shown : ''))
        .fontSize(18)
        .fontFamily(Inter.semibold)
        .fontColor(Palette.ground)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .ellipsisMode(EllipsisMode.START)
        .textAlign(TextAlign.Center)
        .width('100%')
        .constraintSize({ maxWidth: 520 })
        .height(56)
        .padding({ left: 16, right: 16 })
        .borderRadius(18)
        .backgroundColor(alpha(Palette.ink, this.here === null ? 0.35 : 1))
        .margin({ left: 20, right: 20, top: 12, bottom: 12 })
        .onClick(() => this.take())
    }
    .width('100%')
    .layoutWeight(1)
  }
}

/** The card, with the page he slid to over it. */
@ComponentV2
export struct NewAgentCard {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Param ask: NewAgentAsk | null = null;
  @Local computer: string = '';
  @Local tool: string = '';
  /** The coding tools a chat can start with on that computer, each with the account it uses there now, and the one
   * picked. Empty from a computer too old to say: the tools he uses, as before. */
  @Local starts: Array<DeskChatStart> = [];
  @Local startPicked: string = '';
  @Local startsLoading: boolean = false;
  @Local recent: Array<DeskRecent> = [];
  /** The folder new projects are made in on that computer, whole and as he reads it; empty from an older one. */
  @Local projects: string = '';
  @Local projectsShown: string = '';
  @Local loading: boolean = false;
  /** A folder he chose. Nothing, from a team on its own computer, is the team's own folder. */
  @Local place: Place | null = null;
  @Local name: string = '';
  /** The tool's settings for a new agent, with his defaults chosen, and what he changed of them (setting: choice). */
  @Local settings: Array<DeskSetting> = [];
  @Local picks: Map<string, string> = new Map<string, string>();
  @Local starting: boolean = false;
  @Local wrong: string | null = null;
  /** The card stays, starting, until the new agent shows up, and then opens its chat. */
  private waiting: Waiting | null = null;
  /** The computers and tools last seen, so that ones known only after the card opened fill it in then. */
  private seenStations: string = '';
  private seenTools: string = '';

  aboutToAppear(): void {
    this.seenStations = this.stationsKey();
    this.seenTools = this.toolsKey();
    this.fill();
  }

  @Monitor('view')
  changed(): void {
    const stations = this.stationsKey();
    if (stations != this.seenStations) {
      this.seenStations = stations;
      if (this.computer.length == 0) {
        this.fill();
      }
    }
    const tools = this.toolsKey();
    if (tools != this.seenTools) {
      this.seenTools = tools;
      if (this.tool.length == 0) {
        this.tool = this.firstTool();
        this.loadSettings();
      }
    }
    this.arrived();
  }

  stationsKey(): string {
    return this.view === null ? '' : this.view.stations.map((s) => s.id).join(',');
  }

  toolsKey(): string {
    return this.usedTools().map((t) => t.id).join(',');
  }

  // MARK: what the card is filled from

  usedTools(): Array<CodingTool> {
    return this.view === null ? [] : this.view.tools;
  }

  /** The coding tool he uses, when he uses just one: then it is never asked which. */
  onlyTool(): CodingTool | null {
    return this.view === null ? null : this.view.newAgent.tool;
  }

  /** His computer, by its id, when he has just one. */
  onlyComputer(): string | null {
    return this.view === null ? null : this.view.newAgent.computer;
  }

  team(): DeskRoom | null {
    const v = this.view;
    const room = this.ask !== null ? this.ask.room : null;
    if (v === null || room === null) {
      return null;
    }
    const found = v.listed.concat(v.rooms).find((r) => r.id == room);
    return found === undefined ? null : found;
  }

  /** The computer the team is on: one of its agents', or his only one. */
  teamComputer(): string | null {
    const team = this.team();
    if (team === null) {
      return null;
    }
    const on = team.members.find((m) => m.station !== null);
    return on !== undefined ? on.station : this.onlyComputer();
  }

  /** The agent joins the team where it works: opened from a team, on its computer, with no other folder chosen. */
  inTeam(): boolean {
    const at = this.teamComputer();
    return this.team() !== null && this.place === null && at !== null && this.computer == at;
  }

  /** What the computer will call a new team: the core names it by the computer's own rule. */
  teamCalled(): string {
    return teamName(this.name);
  }

  ready(): boolean {
    return !this.starting && this.computer.length > 0 && (this.usedTools().length == 0 || this.tool.length > 0) &&
      (this.inTeam() || (this.place !== null && this.teamCalled().length > 0));
  }

  inProjects(p: Place): boolean {
    return p.make && this.projects.length > 0 && p.folder == this.projects;
  }

  newInProjects(): Place {
    return new Place(this.projects, this.projectsShown, true, false, '', null);
  }

  folderShown(): string | null {
    const p = this.place;
    if (p !== null) {
      return p.make ? 'New folder in ' + p.shown : p.shown;
    }
    const team = this.team();
    return this.inTeam() && team !== null ? team.name : null;
  }

  computerShown(): string | null {
    const found = this.view === null ? undefined : this.view.stations.find((s) => s.id == this.computer);
    return found === undefined ? null : found.name;
  }

  toolShown(): string | null {
    const found = this.usedTools().find((t) => t.id == this.tool);
    return found === undefined ? null : found.name;
  }

  /** What a setting is set to: his change, or the default the core gave. */
  chosen(s: DeskSetting): string {
    const pick = this.picks.get(s.id);
    if (pick !== undefined) {
      const c = s.choices.find((c) => c.id == pick);
      if (c !== undefined) {
        return c.name;
      }
    }
    return s.now;
  }

  prefs(): preferences.Preferences {
    return preferences.getPreferencesSync(this.radio!.abilityContext(), { name: 'airband' });
  }

  /** The tool he used last, when he still uses it; else the only one. */
  firstTool(): string {
    const last = this.prefs().getSync(LAST_TOOL, '') as string;
    if (this.usedTools().some((t) => t.id == last)) {
      return last;
    }
    const only = this.onlyTool();
    return only !== null ? only.id : '';
  }

  /** From where he opened it: the team's computer, else his only one; the tool he used last. */
  fill(): void {
    this.computer = this.teamComputer() ?? this.onlyComputer() ?? '';
    this.tool = this.firstTool();
    this.load();
    this.loadSettings();
  }

  /** The computer's coding tools and the account each uses there. The one he picked last is chosen, else the tool
   * he used last, else the first with an account in use, else the first. */
  loadStarts(): void {
    this.starts = [];
    this.startPicked = '';
    if (this.computer.length == 0) {
      this.startsLoading = false;
      return;
    }
    this.startsLoading = true;
    const asked = this.computer;
    this.radio!.desk.chatStartsAsync(asked).then((found: Array<DeskChatStart>) => {
      if (asked != this.computer) {
        return;
      }
      this.startsLoading = false;
      this.starts = found;
      const last = this.prefs().getSync(LAST_START, '') as string;
      const first = found.find((s) => s.id == last) ?? found.find((s) => this.tool.length > 0 && s.tool == this.tool) ??
        found.find((s) => s.live) ?? (found.length > 0 ? found[0] : undefined);
      if (first !== undefined) {
        this.startPicked = first.id;
        if (first.tool != this.tool) {
          this.tool = first.tool;
          this.loadSettings();
        }
      }
    }).catch((): void => {
      if (asked == this.computer) {
        this.startsLoading = false;
      }
    });
  }

  startChoices(): Array<Choice> {
    return this.starts.map((s) => new Choice(s.id, s.toolName, Mark.Tool, s.tool,
      s.label.length > 0 ? s.label : 'No account in use', s.label.length == 0, s.maker));
  }

  pickStart(pick: string): void {
    const s = this.starts.find((x) => x.id == pick);
    if (s === undefined) {
      return;
    }
    this.startPicked = pick;
    if (s.tool != this.tool) {
      this.tool = s.tool;
      this.loadSettings();
    }
  }

  load(): void {
    this.loadStarts();
    // with no computer picked there is nowhere to list folders from yet
    if (this.computer.length == 0) {
      this.recent = [];
      this.projects = '';
      this.projectsShown = '';
      this.loading = false;
      return;
    }
    this.loading = true;
    const asked = this.computer;
    this.radio!.desk.recentFoldersAsync(asked).then((found) => {
      if (asked != this.computer) {
        return;
      }
      this.loading = false;
      this.recent = found.folders;
      this.projects = found.projects;
      this.projectsShown = found.projectsShown;
      // nowhere he has worked yet, and no team to join: a new folder in the projects folder, which he names
      if (found.folders.length == 0 && found.projects.length > 0 && this.place === null && !this.inTeam()) {
        this.place = this.newInProjects();
        this.name = '';
      }
    }).catch(() => {
      if (asked != this.computer) {
        return;
      }
      // folders that cannot be read leave only the team's own and walking to one
      this.loading = false;
      this.recent = [];
      this.projects = '';
      this.projectsShown = '';
    });
  }

  /** The tool's settings on that computer, with his defaults: changing the computer or the tool asks again. */
  loadSettings(): void {
    this.picks = new Map<string, string>();
    if (this.computer.length == 0 || this.tool.length == 0) {
      this.settings = [];
      return;
    }
    const computer = this.computer;
    const tool = this.tool;
    this.radio!.desk.agentDefaultsAsync(computer, tool).then((found: Array<DeskSetting>) => {
      if (computer == this.computer && tool == this.tool) {
        this.settings = found;
      }
    }).catch(() => {
      if (computer == this.computer && tool == this.tool) {
        this.settings = [];
      }
    });
  }

  setPick(setting: string, choice: string): void {
    const next = new Map<string, string>(this.picks);
    next.set(setting, choice);
    this.picks = next;
  }

  start(): void {
    if (!this.ready()) {
      return;
    }
    const r = this.radio!;
    const v = this.view!;
    this.starting = true;
    this.wrong = null;
    if (this.tool.length > 0) {
      const p = this.prefs();
      p.putSync(LAST_TOOL, this.tool);
      p.flush();
    }
    const found = this.usedTools().find((t) => t.id == this.tool);
    const picked: CodingTool | null = found !== undefined ? found : this.onlyTool();
    const before = new Set<string>();
    v.rooms.forEach((room) => room.members.forEach((m) => before.add(m.id)));
    const settings = new Map<string, string>(this.picks);
    const room = this.ask !== null ? this.ask.room : null;
    // as the account the tool picked uses there, or the one he picked
    const start = this.starts.find((s) => s.id == this.startPicked && s.tool == this.tool);
    if (start !== undefined) {
      const p = this.prefs();
      p.putSync(LAST_START, start.id);
      p.flush();
    }
    const account: string | null = start !== undefined ? start.account ?? null : null;
    if (this.inTeam() && room !== null) {
      const started: Promise<void> = start !== undefined ?
        r.desk.newChatOnAsync(room, this.computer, start.tool, account, settings) :
        r.desk.newAgentSetAsync(room, picked, settings);
      started.then(() => {
        r.refresh();
        this.wait(room, before);
      }).catch((e: Error) => {
        this.starting = false;
        this.wrong = wrongWords(e, 'The chat did not start.');
      });
      return;
    }
    const place = this.place;
    if (place === null) {
      return;
    }
    r.desk.newTeamAsAsync(this.computer, this.teamCalled(), place.folder, place.make,
      this.tool.length > 0 ? this.tool : null, account, settings).then((made: string) => {
      // a team he has just made: the desk already shows it, empty, until its first agent comes
      r.pick(null);
      this.wait(made, before);
    }).catch((e: Error) => {
      this.starting = false;
      this.wrong = wrongWords(e, 'The chat did not start.');
    });
  }

  wait(room: string, before: Set<string>): void {
    this.waiting = new Waiting(room, before);
    this.arrived();
  }

  /** The agent it started has shown up in its team: its chat opens, and the card closes. */
  arrived(): void {
    const waiting = this.waiting;
    const v = this.view;
    if (waiting === null || v === null) {
      return;
    }
    const team = v.rooms.find((r) => r.id == waiting.room);
    if (team === undefined) {
      return;
    }
    const agent = team.members.find((m: DeskMember) => !waiting.before.has(m.id));
    if (agent === undefined) {
      return;
    }
    this.waiting = null;
    const r = this.radio!;
    r.look(team.id, agent.id);
    if (v.agentsOpen) {
      r.showAgents(false);
    }
    r.closeNewAgent();
  }

  // MARK: the pages it slides to

  step(): Step | null {
    const path = this.ask !== null ? this.ask.path : [];
    return path.length > 0 ? path[path.length - 1] : null;
  }

  title(): string {
    const s = this.step();
    if (s === null) {
      return Words.feed.newAgent;
    }
    switch (s.kind) {
      case StepKind.Computer:
        return 'Computer';
      case StepKind.Tool:
        return 'Coding agent';
      case StepKind.Folder:
        return 'Folder';
      case StepKind.Walk:
        return 'Choose a folder';
      default:
        break;
    }
    const setting = this.settings.find((x) => x.id == s.setting);
    return setting !== undefined ? setting.name : '';
  }

  go(kind: StepKind, setting?: string): void {
    this.ask!.push(new Step(kind, setting));
  }

  home(): void {
    this.ask!.home();
  }

  computerChoices(): Array<Choice> {
    return this.view === null ? [] : this.view.stations.map((s) => new Choice(s.id, s.name, Mark.Computer));
  }

  toolChoices(): Array<Choice> {
    return this.usedTools().map((t) => new Choice(t.id, t.name, Mark.Tool));
  }

  pickComputer(pick: string): void {
    this.home();
    if (pick == this.computer) {
      return;
    }
    this.computer = pick;
    this.place = null;
    this.name = '';
    this.load();
    // the tool's settings are as that computer has them: asked again
    this.loadSettings();
  }

  pickTool(pick: string): void {
    this.home();
    if (pick == this.tool) {
      return;
    }
    this.tool = pick;
    this.loadSettings();
  }

  setting(): DeskSetting | null {
    const s = this.step();
    if (s === null) {
      return null;
    }
    const found = this.settings.find((x) => x.id == s.setting);
    return found === undefined ? null : found;
  }

  settingNow(s: DeskSetting): string {
    const pick = this.picks.get(s.id);
    if (pick !== undefined) {
      return pick;
    }
    const c = s.choices.find((c) => c.chosen);
    return c !== undefined ? c.id : '';
  }

  settingChoices(s: DeskSetting): Array<Choice> {
    return s.choices.map((c) => new Choice(c.id, c.name, Mark.None));
  }

  /** A choice that lets the agent do anything without asking is put to him first; picked once he says yes. */
  pickSetting(s: DeskSetting, pick: string): void {
    const now = this.settingNow(s);
    const c: DeskSettingChoice | undefined = s.choices.find((x) => x.id == pick);
    if (c !== undefined && c.asksFirst !== null && pick != now) {
      const ask = c.asksFirst;
      AlertDialog.show({
        title: ask.title,
        message: '',
        backgroundColor: Palette.card,
        primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => {} },
        secondaryButton: {
          value: ask.yes, fontColor: Palette.red, action: () => {
            this.setPick(s.id, pick);
            this.home();
          }
        }
      });
      return;
    }
    this.setPick(s.id, pick);
    this.home();
  }

  /** The team's own folder, the folders his coding tools worked in lately, a new one in projects, or any other. */
  @Builder
  folders() {
    Scroll() {
      Column({ space: 20 }) {
        Column() {
          if (this.team() !== null && this.teamComputer() !== null && this.computer == this.teamComputer()) {
            FolderRow({
              title: this.team()!.name, chosen: this.inTeam(), tapped: () => {
                this.place = null;
                this.name = '';
                this.home();
              }
            })
          }
          if (this.projects.length > 0) {
            if (this.team() !== null && this.computer == this.teamComputer()) {
              Rule()
            }
            FolderRow({
              title: 'New folder in ' + this.projectsShown,
              chosen: this.place !== null && this.inProjects(this.place), tapped: () => {
                this.place = this.newInProjects();
                this.name = '';
                this.home();
              }
            })
          }
          ForEach(this.recent.slice(0, RECENT_SHOWN), (f: DeskRecent, i: number) => {
            if (i > 0 || this.projects.length > 0 || (this.team() !== null && this.computer == this.teamComputer())) {
              Rule()
            }
            FolderRow({
              title: f.shown, chosen: this.place !== null && this.place.folder == f.folder && !this.place.make,
              tapped: () => {
                this.place = new Place(f.folder, f.shown, false, f.team, f.name, null);
                this.name = f.name;
                this.home();
              }
            })
          }, (f: DeskRecent) => f.folder + (this.place !== null && this.place.folder == f.folder && !this.place.make ? '*' : '') +
            (this.projects.length > 0 ? 'p' : ''))
          if (this.loading && this.recent.length == 0) {
            LoadingProgress().width(22).height(22).color(Palette.quiet).margin({ top: 14, bottom: 14 })
          }
        }
        .width('100%')
        .borderRadius(14)
        .backgroundColor(Palette.card)
        .clip(true)
        Row() {
          Text('Choose another folder').fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).layoutWeight(1)
          Glyph($r('app.media.ic_chevron_right'), 20, Palette.dim)
        }
        .width('100%')
        .constraintSize({ minHeight: 50 })
        .padding({ left: 16, right: 10 })
        .borderRadius(14)
        .backgroundColor(Palette.card)
        .opacity(this.computer.length == 0 ? 0.4 : 1)
        .enabled(this.computer.length > 0)
        .onClick(() => this.go(StepKind.Walk))
      }
      .width('100%')
      .padding({ left: 16, right: 16, top: 8, bottom: 20 })
    }
    .width('100%')
    .layoutWeight(1)
    .align(Alignment.Top)
    .scrollBar(BarState.Off)
  }

  /** The card itself: the rows that slide to their choices, the tool's settings, and Start at the foot. */
  @Builder
  card() {
    Scroll() {
      Column({ space: 20 }) {
        // the computer and the coding tool are picked here, a tap each
        Column({ space: 8 }) {
          Heading('Computer', false)
          PickTiles({ all: this.computerChoices(), chosen: this.computer, picked: (id: string) => this.pickComputer(id) })
        }
        .alignItems(HorizontalAlign.Start)
        if (this.starts.length > 0 || this.startsLoading) {
          Column({ space: 8 }) {
            Heading('Coding agent', this.startsLoading)
            PickTiles({ all: this.startChoices(), chosen: this.startPicked, picked: (id: string) => this.pickStart(id) })
          }
          .alignItems(HorizontalAlign.Start)
        } else if (this.usedTools().length > 0) {
          Column({ space: 8 }) {
            Heading('Coding agent', false)
            PickTiles({ all: this.toolChoices(), chosen: this.tool, picked: (id: string) => this.pickTool(id) })
          }
          .alignItems(HorizontalAlign.Start)
        }
        Column() {
          LinkRow({
            title: 'Folder', value: this.folderShown(), loading: this.loading && this.place === null && !this.inTeam(),
            tapped: () => this.go(StepKind.Folder)
          })
          if (this.place !== null && !this.place.team) {
            Rule()
            Row({ space: 12 }) {
              Text('Team').fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink)
              TextInput({ text: this.name, placeholder: 'Name' })
                .fontFamily(Inter.regular)
                .fontSize(17)
                .fontColor(Palette.soft)
                .placeholderColor(Palette.quiet)
                .caretColor(Palette.signal)
                .backgroundColor(Color.Transparent)
                .textAlign(TextAlign.End)
                .layoutWeight(1)
                .onChange((t: string) => {
                  this.name = t;
                })
            }
            .width('100%')
            .constraintSize({ minHeight: 50 })
            .padding({ left: 16, right: 4 })
          }
        }
        .width('100%')
        .borderRadius(14)
        .backgroundColor(Palette.card)
        .clip(true)
        // the core's defaults for a new agent of this tool on this computer, from the computer
        if (this.settings.length > 0) {
          Column() {
            ForEach(this.settings, (s: DeskSetting, i: number) => {
              if (i > 0) {
                Rule()
              }
              LinkRow({ title: s.name, value: this.chosen(s), tapped: () => this.go(StepKind.Setting, s.id) })
            }, (s: DeskSetting) => s.id + s.name + this.chosen(s))
          }
          .width('100%')
          .borderRadius(14)
          .backgroundColor(Palette.card)
          .clip(true)
        }
        if (this.wrong !== null) {
          Text(this.wrong).fontSize(16).fontFamily(Inter.regular).fontColor(Palette.red)
            .width('100%').padding(16).borderRadius(14).backgroundColor(Palette.card)
        }
      }
      .width('100%')
      .padding({ left: 16, right: 16, top: 8, bottom: 20 })
    }
    .width('100%')
    .layoutWeight(1)
    .align(Alignment.Top)
    .scrollBar(BarState.Off)
    Text(this.starting ? 'Starting…' : 'Start')
      .fontSize(18)
      .fontFamily(Inter.semibold)
      .fontColor(Palette.ground)
      .textAlign(TextAlign.Center)
      .width('100%')
      .constraintSize({ maxWidth: 520 })
      .height(56)
      .borderRadius(18)
      .backgroundColor(alpha(Palette.ink, this.ready() || this.starting ? 1 : 0.35))
      .margin({ left: 20, right: 20, top: 12, bottom: 12 })
      .accessibilityText('Start')
      .onClick(() => this.start())
  }

  build() {
    Column() {
      // the bar: Cancel on the card, back on a page it slid to; the page's name in the middle
      Stack() {
        Text(this.title()).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
          .padding({ left: 80, right: 80 }).textOverflow({ overflow: TextOverflow.Ellipsis })
        Row() {
          if (this.step() === null) {
            Text('Cancel').fontSize(17).fontFamily(Inter.regular).fontColor(Palette.soft)
              .padding({ left: 10, right: 10, top: 10, bottom: 10 })
              .onClick(() => this.radio!.closeNewAgent())
          } else {
            Stack() {
              Glyph($r('app.media.ic_arrow_back'), 22, Palette.ink)
            }
            .width(44)
            .height(44)
            .accessibilityText('Back')
            .onClick(() => this.ask!.pop())
          }
        }
        .width('100%')
      }
      .width('100%')
      .height(56)
      .padding({ left: 8, right: 8 })

      if (this.step() === null) {
        this.card()
      } else if (this.step()!.kind == StepKind.Computer) {
        ChoicesPage({ all: this.computerChoices(), chosen: this.computer, picked: (id: string) => this.pickComputer(id) })
      } else if (this.step()!.kind == StepKind.Tool) {
        ChoicesPage({ all: this.toolChoices(), chosen: this.tool, picked: (id: string) => this.pickTool(id) })
      } else if (this.step()!.kind == StepKind.Folder) {
        this.folders()
      } else if (this.step()!.kind == StepKind.Walk) {
        FolderWalk({
          radio: this.radio, computer: this.computer, use: (chosen: Place) => {
            this.place = chosen;
            // a folder that is there gives the team its name; a new one is named by him
            this.name = chosen.name;
            this.home();
          }
        })
      } else if (this.setting() !== null) {
        ChoicesPage({
          all: this.settingChoices(this.setting()!), chosen: this.settingNow(this.setting()!),
          picked: (id: string) => this.pickSetting(this.setting()!, id)
        })
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor(Palette.ground)
  }
}

/**
 * No agent anywhere, on the chat of everyone (FeedView+Top.swift `zeroAgents`): one line and the button that starts
 * one. The microphone below stays: what he says can start one too.
 */
@ComponentV2
export struct ZeroAgents {
  @Param radio: Radio | null = null;

  build() {
    Column({ space: 18 }) {
      Image($r('app.media.mark')).width(64).height(64).borderRadius(15).accessibilityLevel('no')
      Text(Words.feed.noAgents).fontSize(19).fontFamily(Inter.semibold).fontColor(Palette.ink).textAlign(TextAlign.Center)
      Row({ space: 8 }) {
        Glyph($r('app.media.ic_add'), 20, Palette.ground)
        Text(Words.feed.newAgent).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ground)
      }
      .height(52)
      .padding({ left: 24, right: 24 })
      .borderRadius(16)
      .backgroundColor(Palette.ink)
      .onClick(() => {
        const v = this.radio!.view;
        this.radio!.askNewAgent(v !== null ? v.focus.room : null);
      })
    }
    .alignItems(HorizontalAlign.Center)
  }
}
