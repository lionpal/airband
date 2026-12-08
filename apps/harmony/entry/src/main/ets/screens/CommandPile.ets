// The commands of several agents at once (everyone's chat, or a team's), each shown once per team: a pile of the
// badges of its agents that have it, with the team's name (CommandPile.swift). Picking one that several have asks
// which of them runs it; one that one agent has goes to it at once. The rows, the agents to ask about and where his
// words then go are the core's (`Desk.commandRows`, `commandAgents`, `pickCommand`); this only shows them.
import { AgentPick, DeskCommandAgent, DeskCommandRow } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter } from '../core/Theme';
import { AgentBadge, Glyph } from './Marks';

/** The badges of the agents that have a command, each over the one before: at most four, and how many more. */
@ComponentV2
struct Pile {
  @Param agents: Array<AgentPick> = [];

  build() {
    Row({ space: -6 }) {
      ForEach(this.agents.slice(0, 4), (a: AgentPick) => {
        Stack() {
          AgentBadge({ text: a.badge, colour: a.colour, side: 18 })
        }
        .border({ width: 1.5, color: Palette.card, radius: 7.5 })
      }, (a: AgentPick) => a.id)
      if (this.agents.length > 4) {
        Text('+' + (this.agents.length - 4).toString()).fontSize(11).fontFamily(Inter.semibold)
          .fontColor(Palette.quiet).padding({ left: 9 })
      }
    }
  }
}

function rowKey(r: DeskCommandRow): string {
  return r.name + '|' + r.room + '|' + r.agents.map((a) => a.id).join(',') + '|' + r.about + '|' + (r.hint ?? '');
}

/** The list of rows, and the second step once he picked a row several agents have. */
@ComponentV2
export struct CommandPileList {
  @Param radio: Radio | null = null;
  @Param rows: Array<DeskCommandRow> = [];
  @Param title: string = '';
  /** What the box is to hold once a row and its agent are picked. */
  @Event picked: (text: string) => void = (text: string) => {};
  /** The row he picked whose agents he is asked to pick from, with them. */
  @Local asking: DeskCommandRow | null = null;
  @Local agents: Array<DeskCommandAgent> = [];
  private names: string = '';

  /** Other rows: the second step is over. */
  @Monitor('rows')
  changed(): void {
    const now = this.rows.map((r) => r.name).join(',');
    if (now != this.names) {
      this.names = now;
      this.asking = null;
    }
  }

  /** A row he picked: asked which agent runs it when several have it, else straight to its one. */
  pick(r: DeskCommandRow): void {
    const agents = this.radio!.desk.commandAgents(r);
    if (agents.length == 0) {
      this.picked(this.radio!.desk.pickCommand(r, null));
    } else {
      this.agents = agents;
      this.asking = r;
    }
  }

  build() {
    Column() {
      if (this.asking !== null) {
        // the second step: which of its agents runs it, and the way back to the commands
        Row({ space: 8 }) {
          Stack() {
            Glyph($r('app.media.ic_chevron_left'), 18, Palette.soft)
          }
          .width(28)
          .height(28)
          .accessibilityText('Back to the commands')
          .onClick(() => {
            this.asking = null;
          })
          Text(this.asking.which).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.quiet).maxLines(1)
        }
        .padding({ left: 10, right: 10, top: 6, bottom: 2 })
        List() {
          ForEach(this.agents, (a: DeskCommandAgent) => {
            ListItem() {
              Row({ space: 10 }) {
                AgentBadge({ text: a.agent.badge, colour: a.agent.colour, side: 24 })
                Text(a.agent.callsign).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
                if (a.computer !== null) {
                  Text(a.computer).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet).maxLines(1)
                }
              }
              .width('100%')
              .height(48)
              .padding({ left: 16, right: 16 })
              .accessibilityText('Run it on ' + a.agent.callsign + (a.computer !== null ? ', on ' + a.computer : ''))
              .onClick(() => {
                const row = this.asking;
                if (row !== null) {
                  this.picked(this.radio!.desk.pickCommand(row, a.agent.id));
                }
              })
            }
          }, (a: DeskCommandAgent) => a.agent.id)
        }
        .constraintSize({ maxHeight: 5 * 48 + 6 })
        .padding({ bottom: 6 })
      } else {
        Text(this.title).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.quiet)
          .padding({ left: 16, right: 16, top: 14, bottom: 4 })
        List() {
          ForEach(this.rows, (r: DeskCommandRow) => {
            ListItem() {
              Column({ space: 1 }) {
                Row({ space: 6 }) {
                  Text('/' + r.name).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
                  if (r.hint !== null) {
                    Text(r.hint).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet).maxLines(1)
                      .textOverflow({ overflow: TextOverflow.Ellipsis }).flexShrink(1)
                  }
                  Blank()
                  Pile({ agents: r.agents })
                  Text(r.team).fontSize(13).fontFamily(Inter.medium).fontColor(Palette.soft).maxLines(1)
                }
                .width('100%')
                if (r.about.length > 0) {
                  Text(r.about).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.soft).maxLines(1)
                    .textOverflow({ overflow: TextOverflow.Ellipsis })
                }
              }
              .width('100%')
              .alignItems(HorizontalAlign.Start)
              .padding({ left: 16, right: 16, top: 6, bottom: 6 })
              .accessibilityText('/' + r.name + ', ' + r.team + ', ' + r.agents.map((a) => a.callsign).join(', '))
              .onClick(() => this.pick(r))
            }
          }, (r: DeskCommandRow) => rowKey(r))
        }
        .constraintSize({ maxHeight: 5 * 54 + 6 })
        .padding({ bottom: 6 })
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
    .borderRadius(22)
    .backgroundColor(Palette.card)
  }
}
