// The small marks that say who and what at a glance, as Marks.swift draws them: an agent's badge, a count of what
// is unread, the dot for what a team is doing, the header of a line.
import { AgentState, ChatMessage, ChatWho, DeskPin, DeskWorker } from '../core/airband_radio';
import { Palette, Inter, alpha } from '../core/Theme';

/** A symbol of the app's own (resources/base/media/ic_*.svg), in one colour. */
@Builder
export function Glyph(icon: Resource, size: number, colour: ResourceColor) {
  Image(icon).width(size).height(size).fillColor(colour).objectFit(ImageFit.Contain)
}

/** Who an agent is, at a glance: its two characters on its team's colour, in a square with rounded corners. */
@ComponentV2
export struct AgentBadge {
  @Param text: string = '';
  @Param colour: number | null = null;
  @Param side: number = 22;

  build() {
    Text(this.text)
      .width(this.side)
      .height(this.side)
      .textAlign(TextAlign.Center)
      .fontSize(this.side * 0.5)
      .fontFamily(Inter.bold)
      .fontColor(Palette.ground)
      .maxLines(1)
      .backgroundColor(Palette.team(this.colour))
      .borderRadius(this.side * 0.3)
  }
}

/** How many things have been said somewhere he is not looking: a small count. Nothing when there are none. */
@ComponentV2
export struct Unread {
  @Param count: number = 0;

  build() {
    if (this.count > 0) {
      Text(this.count > 99 ? '99+' : this.count.toString())
        .fontSize(11)
        .fontFamily(Inter.bold)
        .fontColor(Palette.ground)
        .constraintSize({ minWidth: 18 })
        .height(18)
        .padding({ left: 5, right: 5 })
        .textAlign(TextAlign.Center)
        .backgroundColor(Palette.ink)
        .borderRadius(9)
    }
  }
}

/**
 * What a team or an agent is doing, as a dot: green and pulsing while working, amber when waiting on him, grey and
 * still when it has stopped without finishing, an empty ring when it has finished.
 */
@ComponentV2
export struct StateDot {
  @Param state: AgentState = AgentState.Idle;
  @Param working: boolean = false;
  @Local spread: number = 1;
  @Local fade: number = 0.6;

  colour(): string {
    if (this.state == AgentState.Asking) {
      return Palette.ask;
    }
    if (this.state == AgentState.Working) {
      return Palette.signal;
    }
    if (this.state == AgentState.Stalled) {
      return Palette.quiet;
    }
    return Palette.dim;
  }

  build() {
    Stack() {
      if (this.state == AgentState.Working || this.working) {
        Circle()
          .width(8)
          .height(8)
          .fillOpacity(0)
          .stroke(Palette.signal)
          .strokeWidth(2)
          .opacity(this.fade)
          .scale({ x: this.spread, y: this.spread })
          .animation({ duration: 1600, curve: Curve.Linear, iterations: -1 })
          .onAppear(() => {
            this.spread = 2.4;
            this.fade = 0;
          })
      }
      if (this.state == AgentState.Idle) {
        Circle().width(8).height(8).fillOpacity(0).stroke(Palette.dim).strokeWidth(1.5)
      } else {
        Circle().width(8).height(8).fill(this.colour())
      }
    }
    .width(8)
    .height(8)
  }
}

/** An agent he pinned, in the row of teams: its badge the height of the row, with its dot on the corner. */
@ComponentV2
export struct PinnedAgent {
  @Param pin: DeskPin | null = null;

  build() {
    if (this.pin !== null) {
      Stack({ alignContent: Alignment.BottomEnd }) {
        AgentBadge({ text: this.pin.badge, colour: this.pin.colour, side: 34 })
        Stack() {
          StateDot({ state: this.pin.state })
        }
        .padding(2.5)
        .backgroundColor(Palette.ground)
        .borderRadius(8)
        .offset({ x: 3, y: 3 })
      }
    }
  }
}

/** Agents' badges, overlapping, each ringed in the colour behind it: the first `most`, then how many more. */
@ComponentV2
export struct BadgePile {
  @Param agents: Array<DeskWorker> = [];
  @Param most: number = 5;
  @Param step: number = 16;
  @Param side: number = 22;
  @Param ground: string = Palette.ground;

  build() {
    Row({ space: this.step - this.side }) {
      ForEach(this.agents.slice(0, this.most), (a: DeskWorker) => {
        Stack() {
          AgentBadge({ text: a.badge, colour: a.colour, side: this.side })
        }
        .backgroundColor(this.ground)
        .border({ width: 2, color: this.ground, radius: this.side * 7 / 22 + 2 })
      }, (a: DeskWorker) => a.id)
      if (this.agents.length > this.most) {
        Text('+' + (this.agents.length - this.most).toString())
          .fontSize(this.side / 2)
          .fontFamily(Inter.bold)
          .fontColor(Palette.soft)
          .height(this.side + 4)
          .constraintSize({ minWidth: this.side + 4 })
          .textAlign(TextAlign.Center)
          .padding({ left: this.side / 4.4, right: this.side / 4.4 })
          .backgroundColor(Palette.raised)
          .border({ width: 2, color: this.ground, radius: this.side * 7 / 22 + 2 })
      }
    }
  }
}

/** One agent in a header: its badge, its name, and its team's name after a dot, smaller and grey. */
@ComponentV2
export struct Who {
  @Param who: ChatWho | null = null;
  @Param textSize: number = 13;
  @Param family: string = Inter.semibold;
  @Param colour: string = Palette.quiet;
  @Param badge: number = 20;

  build() {
    if (this.who !== null) {
      Row({ space: 5 }) {
        if (this.who.badge.length > 0) {
          AgentBadge({ text: this.who.badge, colour: this.who.colour, side: this.badge })
        }
        Text(this.who.name)
          .fontSize(this.textSize)
          .fontFamily(this.family)
          .fontColor(this.colour)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .flexShrink(1)
        if (this.who.team !== null) {
          Text(' · ' + this.who.team)
            .fontSize(this.textSize)
            .fontFamily(Inter.regular)
            .fontColor(Palette.quiet)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .flexShrink(1)
        }
      }
      .alignItems(VerticalAlign.Center)
    }
  }
}

/** The header of a line, one way everywhere: who wrote it, and for a message between agents who it went to. */
@ComponentV2
export struct LineHead {
  @Param m: ChatMessage | null = null;

  build() {
    if (this.m !== null) {
      Row({ space: 6 }) {
        Who({ who: this.m.writer })
        if (this.m.reader !== null) {
          Glyph($r('app.media.ic_arrow_forward'), 12, Palette.dim)
          Who({ who: this.m.reader })
        }
      }
      .alignItems(VerticalAlign.Center)
    }
  }
}

/** A small round button's face: one symbol on a raised circle. */
@Builder
export function RoundIcon(icon: Resource, side: number, glyph: number, tint: string) {
  Stack() {
    Glyph(icon, glyph, tint)
  }
  .width(side)
  .height(side)
  .borderRadius(side / 2)
  .backgroundColor(Palette.raised)
}

/** What sits over the chat: the chat shows through it, darkened (the iPhone blurs it too). */
export function frosted(strength: number): string {
  return alpha(Palette.field, 0.55 + 0.45 * strength);
}
