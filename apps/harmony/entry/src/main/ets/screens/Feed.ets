// The main screen (FeedView.swift): the header, the teams, the chat and the bar, one under another. The chat runs on
// under the buttons: they sit over it, and it fades towards the bottom edge.
import {
  newAgentIn, takingOverLine, AgentState, ChatMessage, DeskOutgoing, DeskPin, DeskPoking_Done, DeskPoking_Sending, DeskRoom, DeskTake,
  DeskUnreachable_AllAway, DeskUnreachable_SomeAway, DeskMember, DeskView, NoteLevel, OpeningState_Here,
  OpeningState_Gone
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { AgentBadge, BadgePile, Glyph, PinnedAgent, RoundIcon, StateDot, Unread, frosted } from './Marks';
import { Mine, Question, Report, TakeBanner, Unsent } from './Messages';
import { Ticker, WorkingFoot } from './WorkingFoot';
import { LivePanel } from './Live';
import { NeedsYouBubble, OpeningLine } from './Away';
import { Bar } from './Bar';
import { AgentMenuButton, PutAwayFoot, TeamMenuButton, putAway, scrollToChip } from './ChipMenus';
import { PasteSheet } from './Onboarding';
import { ZeroAgents } from './NewAgent';
import { AwaySign, HeaderMark } from './Top';

/** Poke: set going again whoever has stopped without finishing, with their badges in it. Faint until someone has. */
@ComponentV2
struct Poke {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  /** Done: a tick for a moment, then the button as it was. */
  @Local pokedNow: boolean = false;
  private wasDone: boolean = false;

  aboutToAppear(): void {
    this.wasDone = this.view !== null && this.view.poking instanceof DeskPoking_Done;
  }

  @Monitor('view')
  poking(): void {
    const done = this.view !== null && this.view.poking instanceof DeskPoking_Done;
    if (done && !this.wasDone) {
      this.pokedNow = true;
      setTimeout(() => {
        this.pokedNow = false;
      }, 1500);
    }
    this.wasDone = done;
  }

  build() {
    if (this.view !== null) {
      Row({ space: 8 }) {
        if (this.view.poked.length > 0 && !this.pokedNow) {
          BadgePile({ agents: this.view.poked, most: 3, step: 12, side: 20, ground: Palette.raised })
        }
        if (this.view.poking instanceof DeskPoking_Sending) {
          LoadingProgress().width(14).height(14).color(Palette.ink)
        } else if (this.pokedNow) {
          Glyph($r('app.media.ic_check'), 15, Palette.signal)
        }
        Text(this.pokedNow ? 'Poked' : 'Poke')
          .fontSize(15)
          .fontFamily(Inter.semibold)
          .fontColor(alpha(Palette.ink, this.view.poked.length == 0 && !this.pokedNow ? 0.3 : 1))
      }
      .height(40)
      .padding({ left: this.view.poked.length == 0 || this.pokedNow ? 16 : 10, right: 16 })
      .borderRadius(13)
      .backgroundColor(alpha(Palette.raised, this.view.poked.length == 0 && !this.pokedNow ? 0.3 : 1))
      .onClick(() => {
        if (this.view!.poked.length > 0 && !(this.view!.poking instanceof DeskPoking_Sending)) {
          this.radio!.poke();
        }
      })
    }
  }
}

/** The top: the list of agents, the mark and the name, and Poke (FeedView+Top.swift `header`). */
@ComponentV2
struct Header {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Param paired: boolean = false;
  @Param wide: boolean = false;

  build() {
    Row({ space: 10 }) {
      if (this.paired && !this.wide) {
        Stack() {
          RoundIcon($r('app.media.ic_menu'), 40, 20, Palette.ink)
        }
        .accessibilityText('Agents')
        .onClick(() => this.radio!.showAgents(true))
      }
      Row({ space: 10 }) {
        HeaderMark({ near: this.view !== null && this.view.near })
        Text('airband').fontSize(26).fontFamily(Inter.bold).fontColor(Palette.ink).letterSpacing(-0.6).maxLines(1)
      }
      .onClick(() => {
        if (this.paired && !this.wide) {
          this.radio!.showAgents(true);
        }
      })
      if (this.view !== null && this.view.unreachable instanceof DeskUnreachable_SomeAway) {
        AwaySign({ radio: this.radio, view: this.view })
      }
      Blank()
      if (this.paired && this.view !== null && this.view.online) {
        Poke({ radio: this.radio, view: this.view })
      }
    }
    .width('100%')
    .padding({ left: 8, right: 12, top: 2, bottom: 6 })
  }
}

/** One chip in the row of teams. */
@ComponentV2
struct Chip {
  @Param label: string = '';
  @Param on: boolean = false;
  @Param dot: AgentState | null = null;
  @Param working: boolean = false;
  @Param colour: number | null = null;
  @Param underlined: boolean = false;
  @Param badge: string | null = null;
  @Param unread: number = 0;
  /** It opens a menu: a small chevron after its name says so. */
  @Param opens: boolean = false;
  @Event tapped: () => void = () => {};

  build() {
    Row({ space: 7 }) {
      if (this.dot !== null) {
        StateDot({ state: this.dot, working: this.working })
      }
      if (this.badge !== null) {
        AgentBadge({ text: this.badge, colour: this.colour, side: 20 })
      }
      Text(this.label)
        .fontSize(14)
        .fontFamily(this.on ? Inter.semibold : Inter.medium)
        .fontColor(this.on ? Palette.ground : Palette.ink)
        .maxLines(1)
        .padding({ bottom: 3 })
        .border(this.underlined ? { width: { bottom: 2 }, color: Palette.team(this.colour) } : { width: 0 })
      if (this.opens && this.on) {
        Glyph($r('app.media.ic_expand_more'), 16, Palette.ground)
      } else if (this.opens) {
        Glyph($r('app.media.ic_expand_more'), 16, Palette.ink)
      }
      if (!this.on) {
        Unread({ count: this.unread })
      }
    }
    .height(40)
    .padding({ left: 14, right: 14 })
    .borderRadius(20)
    .backgroundColor(this.on ? Palette.ink : Palette.field)
    .onClick(() => this.tapped())
  }
}

/** The teams bar: one chip per team, each showing what its agents are doing; inside a team, the team and its agents. */
@ComponentV2
struct Teams {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  private scroller: Scroller = new Scroller();
  private chosen: string = '';

  /** The chip for where he is stays in view, however he got there. */
  @Monitor('view')
  focusMoved(): void {
    const v = this.view;
    if (v === null) {
      return;
    }
    const chosen = v.focus.agent !== null ? 'chip:agent:' + v.focus.agent :
      (v.focus.room !== null ? 'chip:team:' + v.focus.room : 'chip:all');
    if (chosen == this.chosen) {
      return;
    }
    this.chosen = chosen;
    setTimeout(() => scrollToChip(this.getUIContext(), this.scroller, 'chips', 'chips-row', chosen), 50);
  }

  team(): DeskRoom | null {
    const v = this.view!;
    if (v.focus.room !== null) {
      const r = v.rooms.find((r) => r.id == v.focus.room);
      if (r !== undefined) {
        return r;
      }
    }
    if (v.focus.agent !== null) {
      const m = this.radio!.member(v.focus.agent);
      return m === null ? null : m.room;
    }
    return null;
  }

  build() {
    Row() {
      if (this.team() !== null || this.view?.agentMenu?.hidden) {
        Stack({ alignContent: Alignment.TopEnd }) {
          Stack() {
            Glyph($r('app.media.ic_chevron_left'), 22, Palette.ink)
          }
          .width(40)
          .height(40)
          .borderRadius(20)
          .backgroundColor(Palette.field)
          .accessibilityText(Words.feed.allTeams)
          .onClick(() => this.radio!.look(null, null))
          Unread({ count: this.view!.unreadElsewhere }).offset({ x: 5, y: -4 })
        }
        .margin({ left: 8, right: 6 })
      }
      Scroll(this.scroller) {
        Row({ space: 6 }) {
          if (this.view!.agentMenu?.hidden) {
            AgentMenuButton({ radio: this.radio, view: this.view, menu: this.view!.agentMenu, chip: 'chip:agent:' + this.view!.agentMenu!.agent }) {
              Chip({ label: this.view!.hidden.find(a => a.id === this.view!.agentMenu!.agent)?.callsign ?? this.view!.agentMenu!.agent, on: true, opens: true })
            }
          } else if (this.team() !== null) {
            // looked at itself, the team's chip opens its menu (Rename, its colour, a new agent in it)
            if (this.view!.focus.agent === null && this.view!.teamMenu !== null &&
              this.view!.teamMenu.room == this.team()!.id) {
              TeamMenuButton({
                radio: this.radio, menu: this.view!.teamMenu, team: this.team(), chip: 'chip:team:' + this.team()!.id
              }) {
                Chip({
                  label: this.team()!.name, on: true, dot: this.team()!.state, working: this.team()!.working,
                  colour: this.team()!.colour, underlined: true, unread: this.team()!.unread, opens: true
                })
              }
            } else {
              Chip({
                label: this.team()!.name, on: this.view!.focus.agent === null, dot: this.team()!.state,
                working: this.team()!.working, colour: this.team()!.colour, underlined: true, unread: this.team()!.unread,
                tapped: () => this.radio!.look(this.team()!.id, null)
              })
                .id('chip:team:' + this.team()!.id)
            }
            ForEach(this.team()!.members, (a: DeskMember) => {
              // the one he is looking at opens its own menu (Stop, its settings, Rename, Move to, Take over, Archive,
              // End), as the core builds it; the team's chip is the way back to all of them
              if (this.view!.focus.agent == a.id && this.view!.agentMenu !== null && this.view!.agentMenu.agent == a.id) {
                AgentMenuButton({ radio: this.radio, view: this.view, menu: this.view!.agentMenu, chip: 'chip:agent:' + a.id }) {
                  Chip({
                    label: a.number_.length > 0 ? a.number_ : a.callsign, on: true, dot: a.state, badge: a.badge,
                    colour: this.team()!.colour, unread: a.unread, opens: true
                  })
                }
              } else {
                Chip({
                  label: a.number_.length > 0 ? a.number_ : a.callsign, on: this.view!.focus.agent == a.id, dot: a.state,
                  badge: a.badge, colour: this.team()!.colour, unread: a.unread,
                  tapped: () => this.radio!.look(this.team()!.id, this.view!.focus.agent == a.id ? null : a.id)
                })
                  .id('chip:agent:' + a.id)
              }
            }, (a: DeskMember) => a.id + a.state.toString() + a.unread.toString() +
              (this.view!.focus.agent == a.id ? 'on' : '') + (this.view!.agentMenu !== null ? 'm' : ''))
          } else {
            Chip({ label: 'all', on: true, tapped: () => this.radio!.look(null, null) }).id('chip:all')
            ForEach(this.view!.pinned, (pin: DeskPin) => {
              Stack() {
                PinnedAgent({ pin: pin })
              }
              .onClick(() => this.radio!.look(null, pin.agent))
            }, (pin: DeskPin) => pin.agent + pin.state.toString())
            ForEach(this.view!.rooms, (room: DeskRoom) => {
              Chip({
                label: room.name, on: this.view!.focus.room == room.id, dot: room.state, working: room.working,
                colour: room.colour, underlined: true,
                tapped: () => this.radio!.look(this.view!.focus.room == room.id ? null : room.id, null)
              })
                .id('chip:team:' + room.id)
            }, (room: DeskRoom) => room.id + room.state.toString() + (room.working ? 'w' : ''))
          }
        }
        .padding({ left: this.team() !== null ? 0 : 8, right: 8 })
        .id('chips-row')
      }
      .id('chips')
      .scrollable(ScrollDirection.Horizontal)
      .scrollBar(BarState.Off)
      .layoutWeight(1)
      .align(Alignment.Start)
      if (this.team() !== null) {
        // a new agent here: it stays where it is while the chips scroll
        Stack() {
          RoundIcon($r('app.media.ic_add'), 40, 20, Palette.ink)
        }
        .margin({ right: 10 })
        .accessibilityText(newAgentIn(this.team()!.name))
        .onClick(() => this.radio!.askNewAgent(this.team()!.id))
      }
    }
    .width('100%')
    .padding({ bottom: 8 })
  }
}

/** Nothing to show, said in the middle of where it would be. */
@ComponentV2
struct Empty {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;

  /**
   * Paired, every computer heard from, and no agent anywhere, on the chat of everyone: the way to start one. Not
   * while what he sent or said is still to be dealt with, or a notification he opened is being found.
   */
  noAgents(): boolean {
    const v = this.view!;
    return v.noAgents && v.focus.room === null && v.focus.agent === null && v.sending.length == 0 &&
      v.takes.length == 0 && v.opening === null;
  }

  build() {
    Column({ space: 10 }) {
      if (this.view!.connecting) {
        LoadingProgress().width(32).height(32).color(Palette.quiet)
        Text(Words.desk.connecting).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.quiet)
      } else if (this.view!.online && this.noAgents()) {
        ZeroAgents({ radio: this.radio })
      } else if (this.view!.online) {
        Text(this.view!.noAgents ? Words.feed.noAgents : Words.desk.noMessages)
          .fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.quiet).textAlign(TextAlign.Center)
      } else {
        Glyph($r('app.media.ic_wifi_off'), 28, Palette.dim)
        Text(this.view!.cannotReach).fontSize(19).fontFamily(Inter.semibold).fontColor(Palette.ink).textAlign(TextAlign.Center)
        Text() {
          Span(Words.feed.checkOnlineBefore)
          Span(Words.feed.statusCommand).fontFamily('monospace')
          Span(Words.feed.checkOnlineAfter)
        }
        .fontSize(16).fontFamily(Inter.regular).fontColor(Palette.quiet).textAlign(TextAlign.Center)
        Row({ space: 8 }) {
          Glyph($r('app.media.ic_refresh'), 20, Palette.ground)
          Text(Words.feed.tryAgain).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ground)
        }
        .height(46)
        .margin({ top: 12 })
        .padding({ left: 20, right: 20 })
        .borderRadius(15)
        .backgroundColor(Palette.ink)
        .onClick(() => this.radio!.reconnect())
      }
    }
    .width('100%')
    .height('100%')
    .padding({ left: 32, right: 32 })
    .justifyContent(FlexAlign.Center)
  }
}

/** Nothing paired: how to pair, the link `airband pair` prints pasted, and the demo (FeedView+Top.swift `unpaired`). */
@ComponentV2
struct Unpaired {
  @Param radio: Radio | null = null;
  @Local pasting: boolean = false;

  build() {
    Column({ space: 18 }) {
      Text() {
        Span(Words.desk.howToPairBefore)
        Span(Words.desk.pairCommand).fontFamily('monospace').fontColor(Palette.ink)
        Span(Words.desk.howToPairAfter)
      }
      .fontSize(17).fontFamily(Inter.regular).fontColor(Palette.quiet).textAlign(TextAlign.Center)
      Row({ space: 8 }) {
        Glyph($r('app.media.ic_qr_scan'), 20, Palette.ground)
        Text(Words.scanCode).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ground)
      }
      .height(52)
      .padding({ left: 26, right: 26 })
      .borderRadius(16)
      .backgroundColor(Palette.ink)
      .onClick(() => Platform.scan(this.radio!))
      Text(Words.desk.pasteLink).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.quiet)
        .padding(12)
        .onClick(() => {
          this.pasting = true;
        })
      Text(Words.desk.tryDemo).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.quiet)
        .padding(12)
        .onClick(() => this.radio!.tryDemo())
      if (this.radio !== null && this.radio.notice !== null) {
        Text(this.radio.notice.text).fontSize(13).fontFamily(Inter.regular).textAlign(TextAlign.Center)
          .fontColor(this.radio.notice.level == NoteLevel.Error ? Palette.red : Palette.quiet)
      }
    }
    .width('100%')
    .layoutWeight(1)
    .padding(32)
    .justifyContent(FlexAlign.Center)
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

/** One row of the chat: a message, something of his on its way, a take, or who is at work at the foot. */
class Row_ {
  key: string;
  m: ChatMessage | null = null;
  o: DeskOutgoing | null = null;
  t: DeskTake | null = null;
  follows: boolean = false;
  /** The message he opened (from a notification), lit while the chat shows it. */
  lit: boolean = false;
  /** The line under the chat for the message he opened that it does not have. */
  opening: boolean = false;

  constructor(key: string) {
    this.key = key;
  }
}

function rowKey(m: ChatMessage, follows: boolean): string {
  const pictures = m.pictures.map(p => p.id + (p.onPhone !== null ? 'p' : '') + (p.sent ?? '')).join(',');
  const files = m.files.map(f => f.name + (f.sent ?? '')).join(',');
  return [m.id, m.open ? 'o' : '', m.text.length.toString(), m.queued ? 'q' : '', m.heldThere ? 'h' : '',
    m.to.join(','), m.toAgents.join(','), follows ? 'f' : '', m.needsYou ? 'n' : '', m.options.length.toString(),
    m.long ? 'l' : '', m.seen !== null ? 's' : '', m.read ?? '', pictures, files, m.links.length.toString()].join('|');
}

function rows(v: DeskView): Array<Row_> {
  const all: Array<Row_> = [];
  for (let i = 0; i < v.feed.length; i++) {
    const m = v.feed[i];
    // his messages that follow another of his to the same agents within a few minutes: drawn close under it
    let follows = false;
    if (i > 0) {
      const b = v.feed[i - 1];
      follows = b.his && m.his && m.to.length > 0 && m.to.join(',') == b.to.join(',') && m.at >= b.at &&
        m.at - b.at < 600000;
    }
    // a row is drawn again only when its key changes (ArkUI): the key holds all of a message that is shown and
    // can change under the same id, as when his computer says whom his line went to, or a picture arrives
    const lit = v.opening !== null && v.opening.message == m.id && v.opening.state instanceof OpeningState_Here;
    const r = new Row_(rowKey(m, follows) + (lit ? '|lit' : ''));
    r.m = m;
    r.follows = follows;
    r.lit = lit;
    all.push(r);
  }
  if (v.opening !== null && !(v.opening.state instanceof OpeningState_Here)) {
    const gone = v.opening.state instanceof OpeningState_Gone ? (v.opening.state as OpeningState_Gone).said : '';
    const r = new Row_('opening:' + v.opening.message + ':' + gone);
    r.opening = true;
    all.push(r);
  }
  v.sending.forEach((o) => {
    const r = new Row_('o:' + o.id + (o.notDelivered ?? '') + o.stage.toString());
    r.o = o;
    all.push(r);
  });
  v.takes.forEach((t) => {
    const r = new Row_('t:' + t.id + t.line + (t.busy ? 'b' : ''));
    r.t = t;
    all.push(r);
  });
  // who is at work: drawn again as agents start and stop
  all.push(new Row_('working:' + v.working.map((w) => w.id + '.' + w.subagents.toString()).join(',')));
  return all;
}

/** Which chat he is looking at: everyone's, a team's, or one agent's. */
function chosen(v: DeskView): string {
  return (v.focus.room ?? '') + '/' + (v.focus.agent ?? '');
}

/** The end of the chat as it now stands: a change here is something new at its foot. */
function newest(v: DeskView): string {
  const last = v.feed.length > 0 ? v.feed[v.feed.length - 1] : null;
  return (last === null ? '' : last.id + ':' + last.text.length.toString() + ':' + last.pictures.length.toString()) +
    ':' + v.sending.length.toString() + ':' + (v.opening !== null ? v.opening.message : '');
}

/** Paired: the teams, the chat and the bar. */
@ComponentV2
struct Below {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Local barHeight: number = 0;
  /** Is the end of the chat on screen, as it was when his scrolling last came to rest. */
  @Local atEnd: boolean = true;
  /** The first and last rows on screen, as the chat last said: what is not among them is scrolled away. */
  @Local top: number = -1;
  @Local bottom: number = -1;
  private scroller: ListScroller = new ListScroller();
  /** What the agents at work are doing, typed out a letter at a time over their badges. */
  private ticker: Ticker = new Ticker();
  /**
   * Where he was in each chat he scrolled back in, by what he is looking at (`chosen`): the message at the top of
   * the screen. A chat he left at its end has none, and opens at its end again.
   */
  private places: Map<string, string> = new Map<string, string>();
  private lastChosen: string = '';
  private lastNewest: string = '';
  private lastTakes: number = 0;
  private lastLatest: string = '';
  private lastOpening: string = '';
  /** His finger (or a glide) is moving the chat now: what comes in does not pull him to the end meanwhile. */
  private scrolling: boolean = false;

  @Computed
  get selectedMember(): DeskMember | null {
    const id = this.view?.focus.agent;
    return id ? this.radio?.member(id)?.agent ?? null : null;
  }

  @Builder
  agentCard(member: DeskMember) {
    Column({ space: 4 }) {
      Text(member.agentCard.name).fontFamily(Inter.semibold).fontColor(Palette.ink)
      Text(member.agentCard.line).fontColor(Palette.soft)
      if (member.agentCard.purpose) {
        Text(member.agentCard.purpose).fontColor(Palette.ink)
      }
      if (member.state === AgentState.Working && (takingOverLine(member.takingOver) ?? member.doing)) {
        Text(takingOverLine(member.takingOver) ?? member.doing ?? '').fontColor(Palette.signal)
      } else if (member.agentCard.lately ?? member.agentCard.workingOn) {
        Text(member.agentCard.lately ?? member.agentCard.workingOn ?? '').fontColor(Palette.soft)
      }
    }.width('100%').alignItems(HorizontalAlign.Start).padding(12).backgroundColor(Palette.card).borderRadius(16)
  }

  @Computed
  get feedRows(): Array<Row_> {
    return this.view === null ? [] : rows(this.view);
  }

  aboutToAppear(): void {
    const v = this.view;
    if (v !== null) {
      this.lastChosen = chosen(v);
      this.lastNewest = newest(v);
      this.lastTakes = v.takes.length;
    }
    this.ticker.start(() => this.view === null ? [] : this.view.working);
  }

  aboutToDisappear(): void {
    this.ticker.stop();
  }

  /** To the end of the chat, and kept there as more comes. */
  toEnd(): void {
    this.atEnd = true;
    const v = this.view;
    if (v !== null) {
      this.places.delete(chosen(v));
    }
    setTimeout(() => {
      this.scroller.scrollEdge(Edge.Bottom);
    }, 0);
  }

  @Monitor('view')
  moved(): void {
    const v = this.view;
    if (v === null) {
      return;
    }
    // what he now looks at opens where he left it: at its end unless he had scrolled back
    const now = chosen(v);
    if (now != this.lastChosen) {
      this.lastChosen = now;
      this.lastNewest = newest(v);
      this.lastTakes = v.takes.length;
      const place = this.places.get(now);
      const at = place === undefined ? -1 : v.feed.findIndex((m) => m.id == place);
      this.atEnd = at < 0;
      setTimeout(() => {
        if (at >= 0) {
          this.scroller.scrollToIndex(at + (this.selectedMember ? 1 : 0), false, ScrollAlign.START);
        } else {
          this.scroller.scrollEdge(Edge.Bottom);
        }
      }, 0);
      return;
    }
    // what he says himself takes him to the end, wherever he was; and what he said aloud that did not go
    const latest = v.latest !== null && v.latest.sending ? v.latest.message : '';
    const said = latest.length > 0 && latest != this.lastLatest;
    this.lastLatest = latest;
    const took = v.takes.length > this.lastTakes;
    this.lastTakes = v.takes.length;
    const came = newest(v) != this.lastNewest;
    this.lastNewest = newest(v);
    if (said || took || (came && this.atEnd && !this.scrolling)) {
      this.toEnd();
    }
    // opened from a notification: once the chat has it, that message is brought into view
    const o = v.opening;
    if (o === null) {
      this.lastOpening = '';
    } else if (o.state instanceof OpeningState_Here && o.message != this.lastOpening) {
      this.lastOpening = o.message;
      const at = v.feed.findIndex((m) => m.id == o.message);
      if (at >= 0) {
        this.atEnd = false;
        setTimeout(() => {
          this.scroller.scrollToIndex(at + (this.selectedMember ? 1 : 0), true, ScrollAlign.CENTER);
        }, 0);
      }
    }
  }

  /** His scrolling came to rest: where he is, kept for this chat. */
  settled(): void {
    const v = this.view;
    if (v === null) {
      return;
    }
    this.atEnd = this.scroller.isAtEnd();
    if (this.atEnd || this.top < 0 || this.top >= v.feed.length) {
      this.places.delete(chosen(v));
    } else {
      this.places.set(chosen(v), v.feed[this.top].id);
    }
  }

  /**
   * What waits on him (a question, a request for leave) and is not on screen: the nearest first, those above what
   * he is looking at before those below it. Nothing until the chat has said what is on screen.
   */
  @Computed
  get waitingIndices(): Array<number> {
    const waiting: Array<number> = [];
    if (this.view !== null) {
      this.view.feed.forEach((m: ChatMessage, i: number) => {
        if (m.needsYou && m.open) {
          waiting.push(i);
        }
      });
    }
    return waiting;
  }

  @Computed
  get away(): Array<string> {
    const v = this.view;
    if (v === null || this.top < 0) {
      return [];
    }
    const above: Array<string> = [];
    const below: Array<string> = [];
    this.waitingIndices.forEach((i: number) => {
      if (i < this.top) {
        above.push(v.feed[i].id);
      } else if (i > this.bottom) {
        below.push(v.feed[i].id);
      }
    });
    return above.reverse().concat(below);
  }

  /** Bring a message into view, in the middle of the screen. */
  goTo(id: string): void {
    const at = this.view!.feed.findIndex((m) => m.id == id);
    if (at >= 0) {
      this.scroller.scrollToIndex(at + (this.selectedMember ? 1 : 0), true, ScrollAlign.CENTER);
    }
  }

  /** The line of who is at work was tapped: the live panel slides up, and the keyboard goes down. */
  openLive(): void {
    this.getUIContext().getFocusController().clearFocus();
    this.radio!.showLive(true);
  }

  build() {
    Column() {
      if (this.view!.rooms.length > 1 || this.view!.focus.agent !== null || this.view!.focus.room !== null) {
        Teams({ radio: this.radio, view: this.view })
      }
      if (this.view!.feed.length == 0 && this.view!.sending.length == 0 && this.view!.takes.length == 0) {
        Column() {
          if (this.selectedMember !== null) {
            this.agentCard(this.selectedMember)
          }
          Empty({ radio: this.radio, view: this.view })
        }
        .layoutWeight(1)
        // in the chat of an agent he hid or put away, the way to bring it back instead of the bar
        if (putAway(this.view)) {
          PutAwayFoot({ radio: this.radio, view: this.view })
        } else {
          Bar({ radio: this.radio, view: this.view })
        }
      } else {
        Stack({ alignContent: Alignment.Bottom }) {
          List({ space: 14, scroller: this.scroller, initialIndex: this.feedRows.length - 1 + (this.selectedMember ? 1 : 0) }) {
            if (this.selectedMember !== null) {
              ListItem() { this.agentCard(this.selectedMember) }
            }
            ForEach(this.feedRows, (r: Row_) => {
              ListItem() {
                if (r.m !== null) {
                  if (r.m.his) {
                    Mine({ radio: this.radio, m: r.m, follows: r.follows })
                  } else if (r.m.needsYou) {
                    Question({ radio: this.radio, m: r.m })
                  } else {
                    Report({ radio: this.radio, m: r.m })
                  }
                } else if (r.opening) {
                  OpeningLine({ radio: this.radio, opening: this.view!.opening })
                } else if (r.o !== null) {
                  Unsent({ radio: this.radio, o: r.o })
                } else if (r.t !== null) {
                  TakeBanner({ radio: this.radio, take: r.t })
                } else {
                  WorkingFoot({ workers: this.view!.working, ticker: this.ticker, opened: () => this.openLive() })
                }
              }
              // the message he opened from its notification
              .backgroundColor(r.lit ? alpha(Palette.ink, 0.08) : Color.Transparent)
              .borderRadius(18)
            }, (r: Row_) => r.key)
          }
          .width('100%')
          .height('100%')
          .padding({ left: 8, right: 8 })
          .contentStartOffset(6)
          .contentEndOffset(this.barHeight + 10)
          .scrollBar(BarState.Off)
          .onScrollIndex((start: number, end: number) => {
            this.top = Math.max(0, start - (this.selectedMember ? 1 : 0));
            this.bottom = end - (this.selectedMember ? 1 : 0);
          })
          .onScrollStart(() => {
            this.scrolling = true;
          })
          .onScrollStop(() => {
            this.scrolling = false;
            this.settled();
          })
          // questions and requests for leave still waiting on him, scrolled away: a bubble under the teams says
          // how many, and each tap brings the nearest of them into view
          Row() {
            if (this.away.length > 0) {
              NeedsYouBubble({ count: this.away.length, go: () => this.goTo(this.away[0]) })
                .transition(TransitionEffect.OPACITY.animation({ duration: 200 }))
            }
          }
          .width('100%')
          .justifyContent(FlexAlign.Center)
          .position({ x: 0, y: 8 })
          .hitTestBehavior(HitTestMode.Transparent)
          Column() {
            if (this.view!.connecting) {
              Row({ space: 7 }) {
                LoadingProgress().width(12).height(12).color(Palette.quiet)
                Text(Words.desk.connecting).fontSize(13).fontFamily(Inter.medium).fontColor(Palette.soft)
              }
              .padding({ left: 12, right: 12, top: 5, bottom: 5 })
              .borderRadius(14)
              .backgroundColor(frosted(0.5))
            } else if (this.view!.unreachable instanceof DeskUnreachable_AllAway) {
              Row({ space: 6 }) {
                Text(this.view!.cannotReach).fontSize(13).fontFamily(Inter.medium).fontColor(Palette.ask)
                Glyph($r('app.media.ic_refresh'), 13, Palette.soft)
              }
              .height(30)
              .padding({ left: 12, right: 12 })
              .borderRadius(15)
              .backgroundColor(frosted(0.5))
              .onClick(() => this.radio!.reconnect())
            }
            if (putAway(this.view)) {
              PutAwayFoot({ radio: this.radio, view: this.view })
            } else {
              Bar({ radio: this.radio, view: this.view, behind: !this.atEnd, toLatest: () => this.toEnd() })
            }
          }
          .width('100%')
          .linearGradient({
            direction: GradientDirection.Bottom,
            colors: [[alpha(Palette.ground, 0), 0], [alpha(Palette.ground, 0.5), 0.4], [alpha(Palette.ground, 0.82), 1]]
          })
          .onAreaChange((_: Area, now: Area) => {
            const h = now.height as number;
            if (h != this.barHeight) {
              const grew = h > this.barHeight;
              this.barHeight = h;
              // at the end, the end stays just above what grew over it
              if (this.atEnd && grew) {
                setTimeout(() => {
                  this.scroller.scrollEdge(Edge.Bottom);
                }, 0);
              }
            }
          })
        }
        .width('100%')
        .layoutWeight(1)
      }
    }
    .width('100%')
    .layoutWeight(1)
  }
}

@ComponentV2
export struct Feed {
  /** A wide screen: the list of agents is kept open beside the chat, so the header has no button for it. */
  @Param wide: boolean = false;
  @Param radio: Radio | null = null;

  paired(): boolean {
    const v = this.radio !== null ? this.radio.view : null;
    return v !== null && (v.paired || v.demo);
  }

  build() {
    Stack({ alignContent: Alignment.Bottom }) {
      Column() {
        Header({ radio: this.radio, view: this.radio!.view, paired: this.paired(), wide: this.wide })
        if (!this.paired()) {
          Unpaired({ radio: this.radio })
        } else {
          Below({ radio: this.radio, view: this.radio!.view })
        }
      }
      .width('100%')
      .height('100%')
      // the live panel over everything, and the chat dimmed behind it: a tap there, or a pull down, closes it
      if (this.radio!.liveOpen && this.paired()) {
        Column()
          .width('100%')
          .height('100%')
          .backgroundColor(alpha('#000000', 0.4))
          .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
          .accessibilityText('Close')
          .transition(TransitionEffect.OPACITY.animation({ duration: 300 }))
          .onClick(() => this.radio!.showLive(false))
        LivePanel({
          radio: this.radio, items: this.radio!.view !== null ? this.radio!.view.live : [],
          closed: () => this.radio!.showLive(false)
        })
          .transition(TransitionEffect.move(TransitionEdge.BOTTOM).animation({ duration: 300, curve: Curve.EaseOut }))
      }
    }
    .width('100%')
    .height('100%')
  }
}
