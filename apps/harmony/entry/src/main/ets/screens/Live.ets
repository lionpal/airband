// What his agents say and do as it comes in, on a panel slid up over everything from the line that says who is at
// work (LivePanel.swift). The core keeps its lines (`DeskView.live`, the last 100) only while it is open; this
// draws them. A tap on the chat dimmed behind it, a pull down on its top, or back closes it.
import { LiveItem, LiveKind, workingWords } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { AgentBadge, Glyph, frosted } from './Marks';

function clock(ms: number): string {
  const at = new Date(ms);
  const mm = at.getMinutes();
  return at.getHours().toString() + ':' + (mm < 10 ? '0' : '') + mm.toString();
}

function kindColour(kind: LiveKind): string {
  if (kind == LiveKind.Doing) {
    return Palette.quiet;
  }
  if (kind == LiveKind.Note) {
    return alpha(Palette.soft, 0.75);
  }
  if (kind == LiveKind.Said) {
    return Palette.ink;
  }
  return Palette.ask;
}

/** One line: the agent's badge, its name, what it said or is doing, and when. A tap goes to its chat. */
@ComponentV2
struct LiveRow {
  @Param item: LiveItem | null = null;
  @Event open: () => void = () => {};

  build() {
    if (this.item !== null) {
      Row({ space: 9 }) {
        AgentBadge({ text: this.item.badge, colour: this.item.colour, side: 22 })
        // wrapped, up to five lines: enough to read what it is doing, never a wall
        Text() {
          Span(this.item.callsign).fontFamily(Inter.semibold).fontColor(Palette.soft)
          Span('  ')
          Span(this.item.text).fontColor(kindColour(this.item.kind))
        }
        .fontSize(14)
        .fontFamily(Inter.regular)
        .maxLines(5)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .layoutWeight(1)
        Text(clock(this.item.at)).fontSize(11).fontFamily(Inter.regular).fontColor(Palette.dim)
      }
      .width('100%')
      .alignItems(VerticalAlign.Top)
      .padding({ left: 6, right: 6, top: 7, bottom: 7 })
      .onClick(() => this.open())
    }
  }
}

@ComponentV2
export struct LivePanel {
  @Param radio: Radio | null = null;
  /** The lines it shows: the core's. */
  @Param items: Array<LiveItem> = [];
  @Event closed: () => void = () => {};
  /** How far his finger has pulled the panel down, on its way to closing it. */
  @Local pull: number = 0;
  /** Lines came in while he was scrolled back: they wait under a pill. */
  @Local unseen: boolean = false;
  /** The newest line is on screen: a new one scrolls into view. Scrolled back, what he reads stays put. */
  private atEnd: boolean = true;
  private lastId: string = '';
  private scroller: ListScroller = new ListScroller();

  @Monitor('items')
  came(): void {
    const all = this.items;
    const last = all.length > 0 ? all[all.length - 1].id : '';
    if (last == this.lastId) {
      return;
    }
    this.lastId = last;
    if (this.atEnd) {
      setTimeout(() => {
        this.scroller.scrollEdge(Edge.Bottom);
      }, 0);
    } else {
      this.unseen = true;
    }
  }

  words(): string {
    const v = this.radio !== null ? this.radio.view : null;
    if (v === null) {
      return '';
    }
    let subagents = 0;
    v.working.forEach((w) => {
      subagents += w.subagents;
    });
    return workingWords(v.working.map((w) => w.callsign), subagents);
  }

  build() {
    Column() {
      // the grabber and who is at work: pulled down, the panel goes
      Column({ space: 8 }) {
        Row().width(36).height(5).borderRadius(2.5).backgroundColor(Palette.dim)
        Text(this.words()).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.soft).maxLines(1)
      }
      .width('100%')
      .padding({ top: 8, bottom: 8 })
      .gesture(
        PanGesture({ direction: PanDirection.Vertical, distance: 4 })
          .onActionUpdate((e: GestureEvent) => {
            this.pull = Math.max(0, e.offsetY);
          })
          .onActionEnd((e: GestureEvent) => {
            if (e.offsetY > 90 || e.velocityY > 800) {
              this.closed();
            }
            this.getUIContext().animateTo({ duration: 250, curve: Curve.EaseOut }, () => {
              this.pull = 0;
            });
          })
      )
      Stack({ alignContent: Alignment.Bottom }) {
        List({ space: 2, scroller: this.scroller, initialIndex: Math.max(0, this.items.length - 1) }) {
          ForEach(this.items, (item: LiveItem) => {
            ListItem() {
              LiveRow({
                item: item, open: () => {
                  this.radio!.look(null, item.agent);
                  this.closed();
                }
              })
            }
          }, (item: LiveItem) => item.id)
        }
        .width('100%')
        .height('100%')
        .padding({ left: 10, right: 10 })
        // the room under the last line is part of the end
        .contentEndOffset(30)
        .scrollBar(BarState.Off)
        .onScrollStop(() => {
          this.atEnd = this.scroller.isAtEnd();
          if (this.atEnd) {
            this.unseen = false;
          }
        })
        .onReachEnd(() => {
          this.unseen = false;
        })
        if (this.unseen) {
          Row({ space: 5 }) {
            Glyph($r('app.media.ic_arrow_downward'), 14, Palette.ground)
            Text(Words.feed.newLines).fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.ground)
          }
          .height(30)
          .padding({ left: 12, right: 12 })
          .borderRadius(15)
          .backgroundColor(Palette.signal)
          .margin({ bottom: 40 })
          .transition(TransitionEffect.OPACITY.animation({ duration: 200 }))
          .onClick(() => {
            this.unseen = false;
            this.atEnd = true;
            this.scroller.scrollEdge(Edge.Bottom);
          })
        }
      }
      .width('100%')
      .layoutWeight(1)
      // lines scrolled up go under the grabber, not over it
      .clip(true)
    }
    .width('100%')
    .height('62%')
    // the chat behind is blurred away, as the iPhone's material does it
    .backgroundBlurStyle(BlurStyle.Thick)
    .backgroundColor(frosted(0.9))
    .borderRadius({ topLeft: 22, topRight: 22 })
    .border({ width: { top: 1, left: 1, right: 1 }, color: Palette.raised, radius: { topLeft: 22, topRight: 22 } })
    .translate({ y: this.pull })
    .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
  }
}
