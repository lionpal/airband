// How each computer can be reached, drawn (ConnectionPage.swift): his phone, the relay and the computer, with a line
// for each way between them, green when it works, red and crossed when it failed, grey and dashed when it was not
// tried or this pairing has no relay. And the record to copy when something is wrong. All of it is what this phone
// saw itself and kept; nothing here is sent anywhere.
import {
  DeskPath, DeskPath_Failed, DeskPath_Off, DeskPath_Trying, DeskPath_Working, DeskReach, DeskWay
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter } from '../core/Theme';
import { Glyph } from './Marks';
import { computerMark } from './ComputerPictures';
import { Card } from './Accounts';

const FAILED_RED: string = '#F5615C';
const HIGH: number = 134;

function pathKey(p: DeskPath): string {
  if (p instanceof DeskPath_Failed) {
    return 'f' + (p as DeskPath_Failed).why;
  }
  return p.constructor.name;
}

/** Why each way that failed did, a sentence each. Nothing when none failed. */
function failures(r: DeskReach): Array<string> {
  const all: Array<string> = [];
  if (r.relay instanceof DeskPath_Failed) {
    all.push((r.relay as DeskPath_Failed).why);
  }
  if (r.near instanceof DeskPath_Failed) {
    all.push((r.near as DeskPath_Failed).why);
  }
  return all;
}

class Point {
  x: number;
  y: number;

  constructor(x: number, y: number) {
    this.x = x;
    this.y = y;
  }
}

/** A place a way starts, passes or ends at, as a symbol on a raised tile; off when this pairing does not use it. */
@Builder
function Node(icon: Resource, lit: boolean, at: Point) {
  Stack() {
    if (lit) {
      Glyph(icon, 22, Palette.ink)
    } else {
      Glyph(icon, 22, Palette.dim)
    }
  }
  .width(52)
  .height(52)
  .borderRadius(14)
  .backgroundColor(lit ? Palette.raised : Palette.field)
  .border(lit ? { width: 0 } : { width: 1, color: Palette.dim, style: BorderStyle.Dashed, radius: 14 })
  .position({ x: at.x - 26, y: at.y - 26 })
}

/** Where a failed way is crossed out. */
@Builder
function Cross(at: Point) {
  Stack() {
    Glyph($r('app.media.ic_close'), 13, Palette.ground)
  }
  .width(20)
  .height(20)
  .borderRadius(10)
  .backgroundColor(FAILED_RED)
  .position({ x: at.x - 10, y: at.y - 10 })
}

/**
 * One computer's two ways, drawn: the phone on the left, the computer on the right with the straight way between
 * them, and the relay above, with the way through it. What is in use has a brighter run along it, going towards the
 * computer; a way being tried moves.
 */
@ComponentV2
struct WaysDiagram {
  @Param reach: DeskReach | null = null;
  @Param mark: Resource = $r('app.media.ic_monitor');
  @Local w: number = 0;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private canvas: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);
  private timer: number = -1;
  private started: number = Date.now();

  aboutToAppear(): void {
    this.timer = setInterval(() => {
      if (this.moving()) {
        this.draw();
      }
    }, 40);
  }

  aboutToDisappear(): void {
    clearInterval(this.timer);
  }

  phone(): Point {
    return new Point(26, 104);
  }

  mac(): Point {
    return new Point(this.w - 26, 104);
  }

  relay(): Point {
    return new Point(this.w / 2, 26);
  }

  inUse(way: DeskWay): boolean {
    return this.reach !== null && this.reach.now == way;
  }

  /** Something on it moves: a way being tried, or the one in use. */
  moving(): boolean {
    const r = this.reach;
    return r !== null && (r.relay instanceof DeskPath_Trying || r.near instanceof DeskPath_Trying ||
      (r.now !== null && (r.now == DeskWay.Relay ? r.relay : r.near) instanceof DeskPath_Working));
  }

  /** How far the dashes have moved, going towards the computer. */
  phase(): number {
    return -(((Date.now() - this.started) % 1200) / 1200) * 32;
  }

  stroke(parts: Array<Array<Point>>, path: DeskPath, inUse: boolean): void {
    const c = this.canvas;
    const working = path instanceof DeskPath_Working;
    const failed = path instanceof DeskPath_Failed;
    // grey ways are dashed: not tried, being tried, or not there
    const dashed = !working && !failed;
    const colour = working ? Palette.signal : failed ? FAILED_RED : Palette.dim;
    const phase = this.phase();
    for (const p of parts) {
      c.beginPath();
      c.moveTo(p[0].x, p[0].y);
      for (let i = 1; i < p.length; i++) {
        c.lineTo(p[i].x, p[i].y);
      }
      c.globalAlpha = working && !inUse ? 0.55 : 1;
      c.strokeStyle = colour;
      c.lineWidth = inUse ? 3 : 2;
      c.lineCap = 'round';
      c.lineJoin = 'round';
      c.setLineDash(dashed ? [5, 6] : []);
      c.lineDashOffset = dashed && path instanceof DeskPath_Trying ? phase : 0;
      c.stroke();
      if (inUse && working) {
        c.globalAlpha = 0.55;
        c.strokeStyle = '#FFFFFF';
        c.lineWidth = 1.5;
        c.setLineDash([2, 14]);
        c.lineDashOffset = phase;
        c.stroke();
      }
    }
    c.globalAlpha = 1;
    c.setLineDash([]);
  }

  draw(): void {
    const r = this.reach;
    const c = this.canvas;
    if (r === null || this.w <= 0) {
      return;
    }
    c.clearRect(0, 0, c.width, c.height);
    const phone = this.phone();
    const mac = this.mac();
    const relay = this.relay();
    // through the relay: up from the phone, across to the relay, across and down to the computer
    this.stroke([
      [new Point(phone.x, phone.y - 26), new Point(phone.x, relay.y), new Point(relay.x - 26, relay.y)],
      [new Point(relay.x + 26, relay.y), new Point(mac.x, relay.y), new Point(mac.x, mac.y - 26)]
    ], r.relay, this.inUse(DeskWay.Relay));
    // straight: across from the phone to the computer
    this.stroke([[new Point(phone.x + 30, phone.y), new Point(mac.x - 30, mac.y)]], r.near, this.inUse(DeskWay.Near));
  }

  build() {
    if (this.reach !== null) {
      Stack({ alignContent: Alignment.TopStart }) {
        Canvas(this.canvas)
          .width('100%')
          .height(HIGH)
          .onReady(() => this.draw())
        if (this.w > 0) {
          if (this.reach.relay instanceof DeskPath_Failed) {
            Cross(new Point(this.w / 4, 26))
          }
          if (this.reach.near instanceof DeskPath_Failed) {
            Cross(new Point(this.w / 2, 104))
          }
          Node($r('app.media.ic_phone_iphone'), true, this.phone())
          Node($r('app.media.ic_cloud'), !(this.reach.relay instanceof DeskPath_Off), this.relay())
          Node(this.mark, true, this.mac())
        }
      }
      .width('100%')
      .height(HIGH)
      .margin({ top: 6, bottom: 6 })
      .onAreaChange((_: Area, now: Area) => {
        const w = now.width as number;
        if (w != this.w) {
          this.w = w;
          setTimeout(() => this.draw(), 0);
        }
      })
    }
  }
}

/** Settings, Connection: each computer's ways, drawn, and the record to copy. */
@ComponentV2
export struct ConnectionPage {
  @Param radio: Radio | null = null;
  @Local copied: boolean = false;

  aboutToAppear(): void {
    this.radio!.desk.connectionOpen(true);
    this.radio!.refresh();
  }

  aboutToDisappear(): void {
    this.radio!.desk.connectionOpen(false);
    this.radio!.refresh();
  }

  reach(): Array<DeskReach> {
    const v = this.radio !== null ? this.radio.view : null;
    return v !== null && v.reach !== null ? v.reach : [];
  }

  build() {
    Scroll() {
      Column() {
        ForEach(this.reach(), (r: DeskReach) => {
          Column() {
            Row({ space: 8 }) {
              Glyph(computerMark(this.radio!.view, r.id), 18, Palette.soft)
              Text(r.computerName).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.soft)
            }
            .margin({ left: 18, top: 22 })
            Card() {
              Column({ space: 8 }) {
                WaysDiagram({ reach: r, mark: computerMark(this.radio!.view, r.id) })
                ForEach(failures(r), (why: string) => {
                  Text(why).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.soft).width('100%')
                }, (why: string) => why)
              }
              .width('100%')
              .padding({ left: 14, right: 14, top: 8, bottom: 12 })
            }
          }
          .width('100%')
          .alignItems(HorizontalAlign.Start)
        }, (r: DeskReach) => r.id + r.computerName + pathKey(r.relay) + pathKey(r.near) + (r.now === null ? '' : r.now.toString()))
        Card() {
          Text(this.copied ? 'Copied' : 'Copy the connection record')
            .fontSize(17).fontFamily(Inter.regular).fontColor(Palette.signal)
            .width('100%').constraintSize({ minHeight: 56 }).padding({ left: 18, right: 18 })
            .onClick(() => {
              this.radio!.desk.diagnosticsAsync(null).then((record: string) => {
                Platform.copy(record);
                this.copied = true;
              });
            })
        }
        Text('Failed requests and sends, with times. None of your messages are in it, and it stays on this phone.')
          .fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet).margin({ left: 18, right: 18, top: 8 })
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
