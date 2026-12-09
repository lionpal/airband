// The small marks at the end of an agent's row in the list of agents (Marks.swift `AgentMarks`, `TasksButton`): how
// far along its task list is, the coding tool it is, and the computer it is on when he has several. And what the
// row says while a take-over he asked for is under way, or why it failed (TakeOver.swift `takingOverLine`).
import {
  AgentTask, DeskMember, DeskTakeOver_Failed, DeskTakeOver_Taking, DeskView, TaskStatus, tasksDone, tasksShare
} from '../core/airband_radio';
import { Palette, Inter, alpha } from '../core/Theme';
import { Glyph } from './Marks';
import { computerMark } from './ComputerPictures';

/** The width each small mark on an agent's row takes: the same for all, so the rows line up. */
export const SLOT: number = 20;

/** The line its row shows while a take-over he asked for is under way, or why it failed. */
export function takingOverLine(a: DeskMember): string | null {
  if (a.takingOver instanceof DeskTakeOver_Taking) {
    return 'Taking over…';
  }
  if (a.takingOver instanceof DeskTakeOver_Failed) {
    return (a.takingOver as DeskTakeOver_Failed).why;
  }
  return null;
}

/** All that the marks on its row show, for the list's key: it is drawn again when any of it changes. */
export function marksKey(a: DeskMember): string {
  return [a.harness, a.station ?? '', a.tasks.map((t: AgentTask) => t.status.toString()).join(''),
    a.tasks.length.toString(), takingOverLine(a) ?? ''].join('|');
}

/** A coding tool's picture, by the id of its row in the catalogue (the same pictures the iPhone has); null for a
 *  tool this app has none for. The one place a tool is named in the app. */
export function toolMark(id: string): Resource | null {
  switch (id) {
    case 'claude-code':
      return $r('app.media.harness_claude_code');
    case 'codex':
      return $r('app.media.harness_codex');
    case 'opencode':
      return $r('app.media.harness_opencode');
    case 'antigravity-cli':
      return $r('app.media.harness_antigravity_cli');
    default:
      return null;
  }
}

/** A coding tool's mark, by its id, in one colour; a terminal for a tool the app has no mark for. */
@Builder
export function ToolLogo(id: string, side: number, colour: string) {
  if (toolMark(id) !== null) {
    Glyph(toolMark(id)!, side, colour)
  } else {
    Glyph($r('app.media.ic_terminal'), side - 1, colour)
  }
}

/** Two small pictures for an agent: the coding tool it is, and the computer it is on when he has several. */
@ComponentV2
export struct AgentMarks {
  @Param agent: DeskMember | null = null;
  @Param view: DeskView | null = null;

  build() {
    if (this.agent !== null) {
      // each in a slot of its own width, so a laptop and a desktop line up down the list
      Row({ space: 2 }) {
        Stack() {
          ToolLogo(this.agent.harness, 13, Palette.quiet)
        }
        .width(SLOT)
        // the core names its computer only when he has several
        if (this.agent.station !== null) {
          Stack() {
            Glyph(computerMark(this.view, this.agent.station), 14, Palette.quiet)
          }
          .width(SLOT)
        }
      }
      .hitTestBehavior(HitTestMode.Transparent)
      .accessibilityText(this.agent.toolName)
    }
  }
}

/** How far along an agent's task list is: a small ring, filled by the share of its tasks that are done. */
@ComponentV2
export struct TasksDonut {
  @Param tasks: Array<AgentTask> = [];
  @Param side: number = 16;

  build() {
    Progress({ value: tasksShare(this.tasks) * 100, total: 100, type: ProgressType.Ring })
      .width(this.side)
      .height(this.side)
      .color(Palette.signal)
      .backgroundColor(alpha(Palette.dim, 0.6))
      .style({ strokeWidth: 2.5, shadow: false })
  }
}

/** An agent's task list, opened from its ring: each task with whether it is done, being done, or still to do. */
@ComponentV2
struct TaskList {
  @Param tasks: Array<AgentTask> = [];

  build() {
    Scroll() {
      Column({ space: 12 }) {
        ForEach(this.tasks, (t: AgentTask) => {
          Row({ space: 10 }) {
            if (t.status == TaskStatus.Done) {
              Glyph($r('app.media.ic_check_circle'), 18, Palette.signal)
            } else if (t.status == TaskStatus.Active) {
              Glyph($r('app.media.ic_contrast'), 18, Palette.ink)
            } else {
              Glyph($r('app.media.ic_circle'), 18, Palette.dim)
            }
            Text(t.title).fontSize(15).fontFamily(Inter.regular)
              .fontColor(t.status == TaskStatus.Done ? Palette.quiet : Palette.ink).layoutWeight(1)
          }
          .width('100%')
          .alignItems(VerticalAlign.Top)
          .accessibilityGroup(true)
          .accessibilityText(t.title + ', ' + (t.status == TaskStatus.Done ? 'done' : t.status == TaskStatus.Active ?
            'in progress' : 'to do'))
        }, (t: AgentTask, i: number) => i.toString() + t.status.toString() + t.title)
      }
      .width('100%')
      .padding(18)
    }
    .width(300)
    .constraintSize({ maxHeight: 420 })
    .scrollBar(BarState.Off)
  }
}

/** An agent's ring, as a button that opens its list. Nothing when it keeps no list. */
@ComponentV2
export struct TasksButton {
  @Param tasks: Array<AgentTask> = [];
  @Local open: boolean = false;

  @Builder
  list() {
    TaskList({ tasks: this.tasks })
  }

  build() {
    if (this.tasks.length > 0) {
      // a tap target the height of the row, the ring small inside it
      Stack() {
        TasksDonut({ tasks: this.tasks })
      }
      .width(SLOT + 4)
      .height(44)
      .accessibilityText(tasksDone(this.tasks))
      .onClick(() => {
        this.open = true;
      })
      .bindPopup(this.open, {
        builder: this.list,
        placement: Placement.Bottom,
        popupColor: Palette.card,
        backgroundBlurStyle: BlurStyle.NONE,
        onStateChange: (e) => {
          if (!e.isVisible) {
            this.open = false;
          }
        }
      })
    }
  }
}
