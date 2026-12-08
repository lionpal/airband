// What opened the New agent card (NewAgentAsk in RadioModel+Agents.swift), and which of its pages he is on. Kept
// outside the card so that back, the swipe from the edge, can go back a page before it closes the card.

/** The pages the card slides to, as NewAgent.swift's `Step`. */
export enum StepKind {
  Computer,
  Tool,
  Folder,
  Walk,
  Setting
}

export class Step {
  kind: StepKind;
  /** The setting a Setting page is for, by id; empty for the others. */
  setting: string;

  constructor(kind: StepKind, setting?: string) {
    this.kind = kind;
    this.setting = setting ?? '';
  }
}

@ObservedV2
export class NewAgentAsk {
  /** The team it was opened from, by its room id, or nothing. */
  room: string | null;
  /** The pages he slid to, the last on top; none while he is on the card itself. */
  @Trace path: Step[] = [];

  constructor(room: string | null) {
    this.room = room;
  }

  push(step: Step): void {
    this.path = this.path.concat([step]);
  }

  /** Back a page. False when he is on the card itself. */
  pop(): boolean {
    if (this.path.length == 0) {
      return false;
    }
    this.path = this.path.slice(0, this.path.length - 1);
    return true;
  }

  /** Straight back to the card. */
  home(): void {
    this.path = [];
  }
}
