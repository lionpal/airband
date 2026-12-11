// Everyone, each team, and each agent in it, as a list to pick from (AgentsMenu.swift): what he picks is all the feed
// shows, and who hears what he says next. Each row carries the same dot as the teams bar. Hold an agent for what can
// be done with it; Settings stays at the foot.
import {
  newAgentIn, DeskReport, DeskMenuItem, DeskMenuItem_Archive, DeskMenuItem_End, DeskMenuItem_Show, AgentState, CodingTool, DeskArchived, DeskMember, DeskRoom, DeskTeamPick_New, DeskTeamPick_Room, DeskView,
  RadioException, errorWords
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { AgentBadge, Glyph, RoundIcon, StateDot } from './Marks';
import { AgentMarks, SLOT, TasksButton, marksKey, takingOverLine } from './RowMarks';
import { unifiedDataChannel } from '@kit.ArkData';

/** What a name is asked for: a team renamed, an agent renamed, or a new team for an agent. */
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
  title: string;
  line: string;
  button: string;

  constructor(kind: Naming, id: string, name: string, title: string, line: string, button: string) {
    this.kind = kind;
    this.id = id;
    this.name = name;
    this.title = title;
    this.line = line;
    this.button = button;
  }
}

/**
 * Where the list was scrolled to, kept while the app runs (AgentsMenu.swift `MenuPlace`): the list is made anew each
 * time it opens, and opens here. Kept as the row at its top (`all`, `room:<id>`, `agent:<id>`), not a distance, so
 * it holds as rows come and go.
 */
class MenuPlace {
  /** The row at the top of the list as he left it; none, the top of the list. */
  top: string | null = null;
  /** The rows as the list last showed them, in order: for the nearest one still there, once his is gone. */
  order: Array<string> = [];

  /** The row to open at, of `rows`: the one he left at the top; when it is gone, the nearest of those around it that is still there; when none is, the top. */
  opening(rows: Array<string>): string | null {
    const top = this.top;
    if (top === null || rows.includes(top)) {
      return top;
    }
    const at = this.order.indexOf(top);
    if (at < 0) {
      return null;
    }
    for (let step = 1; step < Math.max(this.order.length, 1); step++) {
      for (const i of [at - step, at + step]) {
        if (i >= 0 && i < this.order.length && rows.includes(this.order[i])) {
          return this.order[i];
        }
      }
    }
    return null;
  }
}

const place: MenuPlace = new MenuPlace();

/**
 * One row of the list (AgentsMenu.swift `row`): its dot, its badge or its team's colour, its name with the model and
 * what it is doing small under it, and a tick on the one he is looking at.
 */
@ComponentV2
struct MenuRow {
  @Param dot: AgentState | null = null;
  @Param title: string = '';
  @Param strong: boolean = false;
  @Param on: boolean = false;
  @Param inset: number = 0;
  @Param reserve: number = 0;
  @Param colour: number | null = null;
  @Param hasColour: boolean = false;
  @Param badge: string | null = null;
  @Param lead: string = '';
  @Param engine: Array<string> = [];
  @Param doing: string | null = null;
  @Event tapped: () => void = () => {};

  build() {
    Row({ space: 10 }) {
      if (this.dot !== null) {
        StateDot({ state: this.dot })
      }
      // an agent's badge on its team's colour; a team's own row carries the colour as a small mark
      if (this.badge !== null) {
        AgentBadge({ text: this.badge, colour: this.colour })
      } else if (this.hasColour) {
        Row().width(10).height(10).borderRadius(3).backgroundColor(Palette.team(this.colour))
      }
      Column() {
        Text(this.title).fontSize(17).fontFamily(this.strong ? Inter.semibold : Inter.regular).fontColor(Palette.ink)
          .maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis })
        if (this.lead.length > 0 || this.engine.length > 0 || this.doing !== null) {
          // one line, always: the model stays, and while it works what follows gives way to what it is doing
          Row() {
            if (this.lead.length > 0 && this.doing === null) {
              Text(this.lead + ' · ').fontSize(12).fontFamily(Inter.medium).fontColor(Palette.quiet).maxLines(1)
            }
            if (this.doing !== null) {
              Text(this.doing).fontSize(12).fontFamily(Inter.medium).fontColor(alpha(Palette.signal, 0.9)).maxLines(1)
                .textOverflow({ overflow: TextOverflow.Ellipsis }).flexShrink(1)
            } else {
              Text(this.engine.join(' · ')).fontSize(12).fontFamily(Inter.medium).fontColor(Palette.quiet).maxLines(1)
                .textOverflow({ overflow: TextOverflow.Ellipsis }).flexShrink(1)
            }
          }
          // as wide as the name, so the end of it gives way before the marks over the row
          .width('100%')
        }
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
      if (this.on) {
        Glyph($r('app.media.ic_check'), 18, Palette.signal)
      }
    }
    .width('100%')
    .constraintSize({ minHeight: 44 })
    .padding({ left: 14 + this.inset, right: 14 + this.reserve })
    .borderRadius(14)
    .backgroundColor(this.on ? Palette.card : Color.Transparent)
    .onClick(() => this.tapped())
  }
}

@ComponentV2
export struct Drawer {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Event openSettings: () => void = () => {};
  /** Kept open down the left of a wide screen (an unfolded phone, a tablet), as an iPad keeps it. */
  @Param pinned: boolean = false;
  @Local archivedOpen: boolean = false;
  @Local hiddenOpen: boolean = false;
  @Local naming: NameAsk | null = null;
  /** The team an agent is being held over, while he drags one. */
  @Local over: string | null = null;
  /** The agent he is dragging, by id. */
  private dragging: string | null = null;
  private scroller: Scroller = new Scroller();
  /** Where each row is down the list, by its place's name, as last laid out. */
  private ys: Map<string, number> = new Map<string, number>();
  /** The row to scroll to once it is laid out, as the list opens. */
  private target: string | null = null;

  /** The rows that can be at the top of the list, in order, as it shows them now. */
  rows(): Array<string> {
    const v = this.view!;
    const rows: Array<string> = ['all'];
    v.listed.forEach((room: DeskRoom) => {
      rows.push('room:' + room.id);
      room.members.forEach((a: DeskMember) => rows.push('agent:' + a.id));
    });
    if (this.archivedOpen) {
      v.archived.forEach((a: DeskArchived) => rows.push('agent:' + a.id));
    }
    if (this.hiddenOpen) {
      v.hidden.forEach((a: DeskArchived) => rows.push('agent:' + a.id));
    }
    return rows;
  }

  /** A row was laid out: where it is, and the list put there if it is the one to open at. */
  placed(row: string, y: number): void {
    this.ys.set(row, y);
    if (this.target == row) {
      this.target = null;
      this.scroller.scrollTo({ xOffset: 0, yOffset: y });
    }
  }

  /** The row at the top now, kept for the next time the list opens. */
  keepPlace(): void {
    const off = this.scroller.currentOffset().yOffset;
    const rows = this.rows();
    let top: string | null = null;
    if (off > 1) {
      for (const r of rows) {
        const y = this.ys.get(r);
        if (y !== undefined && y <= off + 1) {
          top = r;
        }
      }
    }
    place.top = top;
    place.order = rows;
  }

  /** An agent dropped on a team, or on one of its agents, joins that team; why not, in the core's words, if not. */
  drop(room: string): void {
    const id = this.dragging;
    this.dragging = null;
    this.over = null;
    const m = id === null ? null : this.radio!.member(id);
    if (m === null || m.room.id == room) {
      return;
    }
    const r = this.radio!;
    r.desk.moveAgentAsync(m.agent.id, new DeskTeamPick_Room(room)).then(() => r.refresh()).catch((e: Error) => {
      r.refresh();
      AlertDialog.show({
        title: e instanceof RadioException ? errorWords((e as RadioException).error) : 'It did not move.',
        message: '',
        backgroundColor: Palette.card,
        confirm: { value: 'OK', fontColor: Palette.signal, action: () => {} }
      });
    });
  }

  /** What is carried while he drags an agent: its badge and its name. */
  @Builder
  dragFace(badge: string, name: string, colour: number | null) {
    Row({ space: 8 }) {
      AgentBadge({ text: badge, colour: colour })
      Text(name).fontSize(16).fontFamily(Inter.medium).fontColor(Palette.ink)
    }
    .padding({ left: 12, right: 12, top: 8, bottom: 8 })
    .borderRadius(12)
    .backgroundColor(Palette.raised)
  }

  close(): void {
    if (this.pinned) {
      return;
    }
    this.radio!.showAgents(false);
  }

  pick(room: string | null, agent: string | null): void {
    this.radio!.look(room, agent);
    this.close();
  }

  pin(a: DeskMember): void {
    const d = this.radio!.desk;
    this.radio!.call('It was not pinned.', a.pinned ? d.unpinAsync(a.id) : d.pinAsync(a.id));
  }

  /** Everything that can be done with an agent, as the core says it can. */
  agentMenu(a: DeskMember): Array<MenuElement> {
    const r = this.radio!;
    const d = r.desk;
    const items: Array<MenuElement> = [];
    items.push({ value: a.pinned ? 'Unpin' : 'Pin', action: () => this.pin(a) });
    if (a.renames) {
      items.push({
        value: 'Rename', action: () => {
          this.naming = new NameAsk(Naming.Agent, a.id, a.callsign, 'Rename agent', 'Say this name to talk to it.', 'Rename');
        }
      });
    }
    this.view!.rooms.filter((o) => a.moveTo.includes(o.id)).forEach((o) => {
      items.push({
        value: 'Move to ' + o.name,
        action: () => r.call('It was not moved.', d.moveAgentAsync(a.id, new DeskTeamPick_Room(o.id)))
      });
    });
    items.push({
      value: 'New team', action: () => {
        this.naming = new NameAsk(Naming.NewTeam, a.id, '', 'New team', a.callsign + ' moves to it.', 'Move');
      }
    });
    if (a.canStop) {
      items.push({ value: 'Stop what it is doing', action: () => r.call('It was not stopped.', d.stopAgentAsync(a.id)) });
    }
    if (a.archives) {
      items.push({ value: 'Archive', action: () => r.call('It was not archived.', d.archiveAgentAsync(a.id, true)) });
      items.push({ value: 'Hide', action: () => r.call('It was not hidden.', d.hideAgentAsync(a.id, true)) });
    }
    if (a.ends) {
      items.push({
        value: 'End this agent', action: () => {
          this.confirmEnd(a.id, a.callsign);
        }
      });
    }
    return items;
  }

  rename(): void {
    const ask = this.naming;
    this.naming = null;
    if (ask === null || ask.name.trim().length == 0) {
      return;
    }
    const r = this.radio!;
    const d = r.desk;
    if (ask.kind == Naming.Team) {
      r.call('It was not renamed.', d.renameTeamAsync(ask.id, ask.name.trim()).then(() => {}));
    } else if (ask.kind == Naming.Agent) {
      r.call('It was not renamed.', d.renameAgentAsync(ask.id, ask.name.trim()).then(() => {}));
    } else {
      r.call('It was not moved.', d.moveAgentAsync(ask.id, new DeskTeamPick_New(ask.name.trim())));
    }
  }

  @Builder
  putAway(title: string, agents: Array<DeskArchived>, open: boolean, top: number, toggle: () => void) {
    if (agents.length > 0) {
      Row({ space: 10 }) {
        Glyph(open ? $r('app.media.ic_expand_more') : $r('app.media.ic_chevron_right'), 16, Palette.soft)
        Text(title).fontSize(15).fontFamily(Inter.medium).fontColor(Palette.soft)
        Text(agents.length.toString()).fontSize(13).fontFamily(Inter.medium).fontColor(Palette.dim)
      }
      .width('100%')
      .height(44)
      .margin({ top: top })
      .padding({ left: 14, right: 14 })
      .opacity(0.7)
      .onClick(toggle)
      if (open) {
        ForEach(agents, (a: DeskArchived) => {
          if (title === 'Hidden') {
            Stack() { this.apartRow(a) }
              .width('100%').bindContextMenu(this.hiddenMenu(a), ResponseType.LongPress)
          } else {
            this.apartRow(a)
          }
        }, (a: DeskArchived) => a.id)
      }
    }
  }

  confirmEnd(id: string, callsign: string): void {
    AlertDialog.show({
      title: 'End ' + callsign + '?',
      message: '',
      backgroundColor: Palette.card,
      primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => {} },
      secondaryButton: {
        value: 'End', fontColor: Palette.red,
        action: () => this.radio!.call('It was not ended.', this.radio!.desk.endAgentAsync(id))
      }
    });
  }

  @Builder
  workerRow(worker: DeskReport) {
    MenuRow({
      dot: worker.state, title: worker.agentCard.name, badge: worker.badge,
      inset: 22 + 12 * Math.min(worker.depth, 4), lead: worker.agentCard.line,
      on: this.view!.focus.agent === worker.id, tapped: () => this.pick(null, worker.id)
    })
  }

  @Builder
  apartRow(a: DeskArchived) {
    MenuRow({
      title: a.callsign, on: this.view!.focus.agent == a.id, inset: 22, badge: a.badge,
      tapped: () => this.pick(null, a.id)
    })
      .opacity(0.55)
      .onAreaChange((_: Area, now: Area) => this.placed('agent:' + a.id, now.position.y as number))
  }

  @Builder
  hiddenMenu(a: DeskArchived) {
    Menu() {
      ForEach(this.radio!.desk.hiddenAgentMenu(a.id)?.items ?? [], (item: DeskMenuItem) => {
        if (item instanceof DeskMenuItem_Show) {
          MenuItem({ content: 'Show' }).onClick(() => this.radio!.call('It was not shown.', this.radio!.desk.hideAgentAsync(a.id, false)))
        } else if (item instanceof DeskMenuItem_Archive) {
          MenuItem({ content: 'Archive' }).onClick(() => this.radio!.call('It was not archived.', this.radio!.desk.archiveAgentAsync(a.id, true)))
        } else if (item instanceof DeskMenuItem_End) {
          MenuItem({ content: 'End\u2026' }).onClick(() => this.confirmEnd(a.id, a.callsign))
        }
      })
    }
  }

  @Builder
  nameSheet() {
    if (this.naming !== null) {
      Column({ space: 14 }) {
        Text(this.naming.title).fontSize(20).fontFamily(Inter.semibold).fontColor(Palette.ink)
        Text(this.naming.line).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
        TextInput({ text: this.naming.name, placeholder: 'Name' })
          .fontFamily(Inter.regular)
          .fontSize(17)
          .fontColor(Palette.ink)
          .placeholderColor(Palette.quiet)
          .caretColor(Palette.signal)
          .backgroundColor(Palette.field)
          .borderRadius(12)
          .height(48)
          .defaultFocus(true)
          .onChange((t: string) => {
            if (this.naming !== null) {
              this.naming.name = t;
            }
          })
          .onSubmit(() => this.rename())
        Text(this.naming.button)
          .fontSize(17)
          .fontFamily(Inter.semibold)
          .fontColor(Palette.ground)
          .textAlign(TextAlign.Center)
          .width('100%')
          .height(50)
          .borderRadius(14)
          .backgroundColor(Palette.ink)
          .onClick(() => this.rename())
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .padding({ left: 20, right: 20, top: 24, bottom: 24 })
    }
  }

  build() {
    if (this.radio !== null && this.view !== null) {
      Stack({ alignContent: Alignment.Start }) {
        if (this.view.agentsOpen && !this.pinned) {
          // the chat behind, dimmed; a tap on it closes the list
          Column()
            .width('100%')
            .height('100%')
            .backgroundColor('#73000000')
            .transition(TransitionEffect.OPACITY.animation({ duration: 200 }))
            .onClick(() => this.close())
        }
        if (this.view.agentsOpen || this.pinned) {
          Column() {
            Scroll(this.scroller) {
              Column() {
                MenuRow({
                  title: 'all agents', strong: true,
                  on: this.view.focus.room === null && this.view.focus.agent === null,
                  tapped: () => this.pick(null, null)
                })
                  .onAreaChange((_: Area, now: Area) => this.placed('all', now.position.y as number))
                ForEach(this.view.listed, (room: DeskRoom) => {
                  Stack({ alignContent: Alignment.End }) {
                    MenuRow({
                      dot: room.state, title: room.name, strong: true, reserve: 40, colour: room.colour, hasColour: true,
                      on: this.view!.focus.room == room.id && this.view!.focus.agent === null,
                      tapped: () => {
                        // a second tap on the one he is looking at goes back to everyone
                        const was = this.view!.focus.room == room.id && this.view!.focus.agent === null;
                        this.pick(was ? null : room.id, null);
                      }
                    })
                      .bindContextMenu(this.teamMenu(room), ResponseType.LongPress)
                    // a new agent for this team: the New agent card, filled in as the team has it
                    Stack() {
                      RoundIcon($r('app.media.ic_add'), 34, 17, Palette.ink)
                    }
                    .margin({ right: 6 })
                    .accessibilityText(newAgentIn(room.name))
                    .onClick(() => this.radio!.askNewAgent(room.id))
                  }
                  .margin({ top: 4 })
                  // ringed in its colour while an agent is held over it
                  .border(this.over == room.id ? { width: 2, color: Palette.team(room.colour), radius: 14 } : { width: 0 })
                  .onAreaChange((_: Area, now: Area) => this.placed('room:' + room.id, now.position.y as number))
                  .onDragEnter(() => {
                    this.over = room.id;
                  })
                  .onDragLeave(() => {
                    if (this.over == room.id) {
                      this.over = null;
                    }
                  })
                  .onDrop((e: DragEvent) => {
                    e.setResult(DragResult.DRAG_SUCCESSFUL);
                    this.drop(room.id);
                  })
                  ForEach(room.members, (a: DeskMember) => {
                    Stack({ alignContent: Alignment.End }) {
                      MenuRow({
                        dot: a.state, title: a.callsign, inset: 22, colour: room.colour, badge: a.badge,
                        // room kept at the end for the marks laid over the row
                        reserve: (a.station === null ? 24 : 46) + (a.tasks.length > 0 ? 24 : 0) + 24,
                        lead: a.model, engine: [a.effort, a.terminal ? 'terminal' : ''].filter((s) => s.length > 0),
                        doing: takingOverLine(a) ?? a.doing,
                        on: this.view!.focus.agent == a.id,
                        tapped: () => this.pick(room.id, this.view!.focus.agent == a.id ? null : a.id)
                      })
                        .bindMenu(this.agentMenu(a))
                      // how far along its task list is, when it keeps one (tap for the list); which tool it is, and
                      // which computer it is on when there are several; then its pin last, at the edge
                      Row() {
                        TasksButton({ tasks: a.tasks })
                        AgentMarks({ agent: a, view: this.view })
                        Stack() {
                          Glyph($r('app.media.ic_pin'), 14, a.pinned ? Palette.ink : Palette.dim)
                        }
                        .width(SLOT + 4)
                        .height(44)
                        .accessibilityText((a.pinned ? 'Unpin ' : 'Pin ') + a.callsign)
                        .onClick(() => this.pin(a))
                      }
                      .margin({ right: 12 })
                      // a tap between the marks is the row's
                      .hitTestBehavior(HitTestMode.Transparent)
                    }
                    .onAreaChange((_: Area, now: Area) => this.placed('agent:' + a.id, now.position.y as number))
                    // hold and drag it onto another team
                    .dragPreview(this.dragFace(a.badge, a.callsign, room.colour))
                    .onDragStart((e: DragEvent) => {
                      this.dragging = a.id;
                      const text = new unifiedDataChannel.PlainText();
                      text.textContent = a.id;
                      e.setData(new unifiedDataChannel.UnifiedData(text));
                      const info: DragItemInfo = {};
                      return info;
                    })
                    .onDragEnd(() => {
                      this.over = null;
                    })
                    .onDragEnter(() => {
                      this.over = room.id;
                    })
                    .onDragLeave(() => {
                      if (this.over == room.id) {
                        this.over = null;
                      }
                    })
                    .onDrop((e: DragEvent) => {
                      e.setResult(DragResult.DRAG_SUCCESSFUL);
                      this.drop(room.id);
                    })
                    ForEach(this.view!.workers.filter(w => w.under === a.id), (w: DeskReport) => {
                      this.workerRow(w)
                    }, (w: DeskReport) => w.id + w.agentCard.line + w.state.toString() + (this.view!.focus.agent === w.id))
                  }, (a: DeskMember) => a.id + a.state.toString() + (a.pinned ? 'p' : '') + (a.doing ?? '') + a.model +
                    a.effort + marksKey(a))
                }, (room: DeskRoom) => room.id + room.name + room.members.length.toString() + room.state.toString())
                ForEach(this.view.workers.filter(w => w.under === null), (w: DeskReport) => {
                  this.workerRow(w)
                }, (w: DeskReport) => w.id + w.agentCard.line + w.state.toString() + (this.view!.focus.agent === w.id))
                // the New agent card, filled from the team he is in, if any
                if (this.view.online) {
                  Row({ space: 10 }) {
                    Glyph($r('app.media.ic_add'), 18, Palette.soft)
                    Text(Words.feed.newAgent).fontSize(16).fontFamily(Inter.medium).fontColor(Palette.soft)
                  }
                  .width('100%')
                  .constraintSize({ minHeight: 44 })
                  .margin({ top: 6 })
                  .padding({ left: 14, right: 14 })
                  .onClick(() => this.radio!.askNewAgent(this.view!.focus.room))
                }
                this.putAway('Archived', this.view.archived, this.archivedOpen, 14, () => {
                  this.archivedOpen = !this.archivedOpen;
                })
                this.putAway('Hidden', this.view.hidden, this.hiddenOpen, 6, () => {
                  this.hiddenOpen = !this.hiddenOpen;
                })
              }
              .width('100%')
              .padding({ left: 12, right: 12, top: 18, bottom: 10 })
            }
            .layoutWeight(1)
            .align(Alignment.Top)
            .scrollBar(BarState.Off)
            // opened again, it is where he left it
            .onAppear(() => {
              this.target = place.opening(this.rows());
            })
            .onDidScroll(() => this.keepPlace())
            // Settings stays at the bottom, whatever the list above it is scrolled to
            Divider().color(Palette.raised).strokeWidth(1)
            Row({ space: 10 }) {
              Glyph($r('app.media.ic_settings'), 22, Palette.ink)
              Text('Settings').fontSize(17).fontFamily(Inter.medium).fontColor(Palette.ink)
            }
            .width('100%')
            .height(52)
            .padding({ left: 26, right: 26 })
            .onClick(() => {
              this.close();
              this.openSettings();
            })
          }
          .width(320)
          .height('100%')
          .backgroundColor(this.pinned ? Palette.card : Palette.ground)
          .transition(TransitionEffect.translate({ x: -320 }).animation({ duration: 250, curve: Curve.EaseOut }))
        }
      }
      .height('100%')
      .width(this.pinned ? 320 : '100%')
      .hitTestBehavior(this.view.agentsOpen || this.pinned ? HitTestMode.Default : HitTestMode.Transparent)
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

  @Builder
  teamMenu(room: DeskRoom) {
    Menu() {
      MenuItem({ content: 'Rename team' })
        .onClick(() => {
          this.naming = new NameAsk(Naming.Team, room.id, room.name, 'Rename team', 'Its agents keep working in it.', 'Rename');
        })
    }
  }
}
