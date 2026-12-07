// Drawing on a picture (Markup.swift): a picture full screen, to zoom into and move around, with a pen. What he
// draws is drawn onto the picture when he is done, and that picture is the one sent: in the tray in place of the
// one he drew on, or, for a picture in the chat, as a new one in the tray for his next message.

import { image } from '@kit.ImageKit';
import { drawing } from '@kit.ArkGraphics2D';
import { ChatMessage, NoteLevel } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { jpegOf, notDrawn, readPicture, rules } from '../core/Attach';
import { Palette, Inter } from '../core/Theme';
import { ReplyWay, ViewerGlyph, ViewerReplyBar } from './Viewer';

/** A colour the pen draws in. Pink first: it shows on almost any picture. */
class PenColour {
  name: string;
  red: number;
  green: number;
  blue: number;

  constructor(name: string, red: number, green: number, blue: number) {
    this.name = name;
    this.red = red;
    this.green = green;
    this.blue = blue;
  }

  css(): string {
    return 'rgb(' + this.red + ',' + this.green + ',' + this.blue + ')';
  }
}

const penColours: PenColour[] = [
  new PenColour('Pink', 255, 0x2D, 0x95),
  new PenColour('Red', 255, 0x3B, 0x30),
  new PenColour('Yellow', 255, 0xD6, 0x0A),
  new PenColour('Green', 0x30, 0xD1, 0x58),
  new PenColour('Blue', 0x0A, 0x84, 255),
  new PenColour('White', 255, 255, 255),
  new PenColour('Black', 0, 0, 0)
];

/** How wide the pen draws, in vp on the screen. */
const pen: number = 5;

/**
 * One line he drew: its points as fractions of the picture's width and height (x, y, x, y...), and its width as a
 * fraction of the picture's long side, so it lands in the same place at any size the picture is shown or sent.
 */
class PenStroke {
  points: number[] = [];
  colour: PenColour;
  width: number;

  constructor(colour: PenColour, width: number) {
    this.colour = colour;
    this.width = width;
  }
}

/** The picture in this file with his lines drawn on it, as JPEG, for the tray to make ready as it does any photo. */
async function flatten(path: string, strokes: PenStroke[]): Promise<ArrayBuffer> {
  const picture = await readPicture(path, rules().photoLongSide, true);
  const size = (await picture.getImageInfo()).size;
  const canvas = new drawing.Canvas(picture);
  const long = Math.max(size.width, size.height);
  for (const s of strokes) {
    if (s.points.length < 2) {
      continue;
    }
    const brush = new drawing.Pen();
    brush.setAntiAlias(true);
    brush.setColor({ alpha: 255, red: s.colour.red, green: s.colour.green, blue: s.colour.blue });
    brush.setStrokeWidth(s.width * long);
    brush.setCapStyle(drawing.CapStyle.ROUND_CAP);
    brush.setJoinStyle(drawing.JoinStyle.ROUND_JOIN);
    const line = new drawing.Path();
    line.moveTo(s.points[0] * size.width, s.points[1] * size.height);
    // one touch is a dot: a line of no length, with its round ends
    if (s.points.length == 2) {
      line.lineTo(s.points[0] * size.width + 0.01, s.points[1] * size.height);
    }
    for (let i = 2; i + 1 < s.points.length; i += 2) {
      line.lineTo(s.points[i] * size.width, s.points[i + 1] * size.height);
    }
    canvas.attachPen(brush);
    canvas.drawPath(line);
    canvas.detachPen();
  }
  const jpeg = await jpegOf(picture, 0.95);
  picture.release();
  return jpeg;
}

/**
 * A picture full screen, with the pen. Its buttons are in a bar of their own above the picture: Close on the left;
 * on the right the pen, while it is on its colour and Undo, and Done once he has drawn. Close shuts it, and so does
 * a swipe down (or up) while the pen is off. Pen off: pinch to zoom, drag to move around. Pen on: a finger draws.
 * Done hands over the picture with his lines on it. Opened from a picture in the chat (`reply`), a bar under it has
 * the microphone and the keyboard, as the viewer has.
 */
@ComponentV2
export struct MarkupScreen {
  @Param radio: Radio | null = null;
  /** The picture's file. */
  @Param path: string = '';
  /** The pen is on from the start. */
  @Param drawing: boolean = false;
  /** The message the picture is from, for the microphone and the keyboard under it; nothing for one in the tray. */
  @Param reply: ChatMessage | null = null;
  @Event close: () => void = () => {};
  @Event done: (drawn: ArrayBuffer) => void = (drawn: ArrayBuffer) => {};
  /** The microphone or the keyboard: his message about the picture, with his lines drawn on it when he drew. */
  @Event replied: (way: ReplyWay, drawn: ArrayBuffer | null) => void = (way: ReplyWay, drawn: ArrayBuffer | null) => {};
  @Local picture: image.PixelMap | null = null;
  /** How many lines he has drawn: the lines themselves are drawn on the canvas, not by the screen. */
  @Local lines: number = 0;
  @Local penOn: boolean = false;
  @Local colour: number = 0;
  @Local choosing: boolean = false;
  @Local finishing: boolean = false;
  @Local pull: number = 0;
  /** The picture fitted whole inside the space between the bars, in vp. */
  @Local fitWidth: number = 0;
  @Local fitHeight: number = 0;
  @Local zoom: number = 1;
  @Local x: number = 0;
  @Local y: number = 0;
  private strokes: PenStroke[] = [];
  private line: PenStroke | null = null;
  private settled: number = 1;
  private restX: number = 0;
  private restY: number = 0;
  private spaceWidth: number = 0;
  private spaceHeight: number = 0;
  private pictureWidth: number = 0;
  private pictureHeight: number = 0;
  private context: CanvasRenderingContext2D = new CanvasRenderingContext2D(new RenderingContextSettings(true));

  aboutToAppear(): void {
    this.penOn = this.drawing;
    readPicture(this.path, rules().photoLongSide, false).then(async (p: image.PixelMap) => {
      const size = (await p.getImageInfo()).size;
      this.pictureWidth = size.width;
      this.pictureHeight = size.height;
      this.picture = p;
      this.fit();
    }).catch(() => {
      this.radio!.tell('The picture couldn’t be opened.', NoteLevel.Error);
      this.close();
    });
  }

  aboutToDisappear(): void {
    if (this.picture !== null) {
      this.picture.release();
    }
  }

  fit(): void {
    if (this.pictureWidth <= 0 || this.pictureHeight <= 0 || this.spaceWidth <= 0 || this.spaceHeight <= 0) {
      return;
    }
    const k = Math.min(this.spaceWidth / this.pictureWidth, this.spaceHeight / this.pictureHeight);
    this.fitWidth = this.pictureWidth * k;
    this.fitHeight = this.pictureHeight * k;
  }

  /** The lines, drawn again on the canvas over the picture. */
  redraw(): void {
    const c = this.context;
    const w = this.fitWidth;
    const h = this.fitHeight;
    c.clearRect(0, 0, w, h);
    const all = this.line === null ? this.strokes : this.strokes.concat([this.line]);
    for (const s of all) {
      if (s.points.length < 2) {
        continue;
      }
      const width = s.width * Math.max(w, h);
      c.strokeStyle = s.colour.css();
      c.fillStyle = s.colour.css();
      c.lineWidth = width;
      c.lineCap = 'round';
      c.lineJoin = 'round';
      if (s.points.length == 2) {
        c.beginPath();
        c.arc(s.points[0] * w, s.points[1] * h, width / 2, 0, Math.PI * 2);
        c.fill();
        continue;
      }
      c.beginPath();
      c.moveTo(s.points[0] * w, s.points[1] * h);
      for (let i = 2; i + 1 < s.points.length; i += 2) {
        c.lineTo(s.points[i] * w, s.points[i + 1] * h);
      }
      c.stroke();
    }
  }

  /** The pen: a line follows the finger, in the picture's own fractions. Zoomed in, it draws finer on the picture. */
  touched(e: TouchEvent): void {
    if (!this.penOn || this.fitWidth <= 0 || this.fitHeight <= 0 || e.touches.length == 0) {
      return;
    }
    const t = e.touches[0];
    const px = Math.min(Math.max(t.x / this.fitWidth, 0), 1);
    const py = Math.min(Math.max(t.y / this.fitHeight, 0), 1);
    if (e.type == TouchType.Down) {
      this.choosing = false;
      this.line = new PenStroke(penColours[this.colour], pen / Math.max(this.fitWidth, this.fitHeight) / this.zoom);
      this.line.points.push(px, py);
    } else if (e.type == TouchType.Move && this.line !== null) {
      this.line.points.push(px, py);
    } else if ((e.type == TouchType.Up || e.type == TouchType.Cancel) && this.line !== null) {
      this.strokes.push(this.line);
      this.line = null;
      this.lines = this.strokes.length;
    }
    this.redraw();
  }

  undo(): void {
    this.strokes.pop();
    this.lines = this.strokes.length;
    this.redraw();
  }

  zoomTo(scale: number): void {
    this.zoom = scale;
    this.settled = scale;
    this.x = 0;
    this.y = 0;
    this.restX = 0;
    this.restY = 0;
  }

  /** His lines drawn onto the picture, and handed over. */
  finish(): void {
    if (this.finishing) {
      return;
    }
    this.finishing = true;
    flatten(this.path, this.strokes).then((drawn: ArrayBuffer) => {
      this.done(drawn);
      this.close();
    }).catch(() => {
      this.radio!.tell(notDrawn, NoteLevel.Error);
      this.close();
    });
  }

  /** The microphone or the keyboard: his message about the picture, with his lines drawn on it when he drew. */
  send(way: ReplyWay): void {
    if (this.finishing) {
      return;
    }
    if (this.strokes.length == 0) {
      this.replied(way, null);
      return;
    }
    this.finishing = true;
    flatten(this.path, this.strokes).then((drawn: ArrayBuffer) => {
      this.finishing = false;
      this.replied(way, drawn);
    }).catch(() => {
      this.finishing = false;
      this.radio!.tell(notDrawn, NoteLevel.Error);
    });
  }

  @Builder
  tools() {
    Row() {
      if (this.penOn) {
        Stack() {
          ViewerGlyph($r('app.media.ic_undo'), false)
        }
        .opacity(this.lines == 0 ? 0.4 : 1)
        .accessibilityText('Undo')
        .onClick(() => {
          if (this.lines > 0) {
            this.undo();
          }
        })
        Stack() {
          Circle().width(22).height(22).fill(penColours[this.colour].css()).stroke(Palette.ink).strokeWidth(2)
        }
        .width(40)
        .height(40)
        .borderRadius(20)
        .backgroundColor(Palette.raised)
        .margin({ left: 5, right: 5 })
        .accessibilityText('Color')
        .accessibilityDescription(penColours[this.colour].name)
        .onClick(() => {
          this.choosing = !this.choosing;
        })
      }
      Stack() {
        if (this.penOn) {
          ViewerGlyph($r('app.media.ic_draw'), true)
        } else {
          ViewerGlyph($r('app.media.ic_draw'), false)
        }
      }
      .accessibilityText('Draw')
      .onClick(() => {
        this.penOn = !this.penOn;
        this.choosing = false;
      })
      if (this.lines > 0) {
        Text('Done')
          .fontSize(16)
          .fontFamily(Inter.semibold)
          .fontColor(Palette.ground)
          .height(38)
          .padding({ left: 18, right: 18 })
          .borderRadius(19)
          .backgroundColor(Palette.ink)
          .opacity(this.finishing ? 0.5 : 1)
          .margin({ left: 4 })
          .onClick(() => this.finish())
      }
    }
  }

  build() {
    if (this.radio !== null) {
      Column() {
        Column() {
          Row({ space: 6 }) {
            Stack() {
              ViewerGlyph($r('app.media.ic_close'), false)
            }
            .accessibilityText('Close')
            .onClick(() => this.close())
            Blank()
            this.tools()
          }
          .width('100%')
          .padding({ left: 8, right: 8, top: 2, bottom: 2 })
          // the colours, in the bar under its buttons: they open there and never over the picture
          if (this.penOn && this.choosing) {
            Row({ space: 2 }) {
              ForEach(penColours, (c: PenColour, i: number) => {
                Stack() {
                  Circle().width(28).height(28).fill(c.css()).stroke(Palette.ink).strokeWidth(i == this.colour ? 3 : 1)
                    .strokeOpacity(i == this.colour ? 1 : 0.5)
                }
                .width(44)
                .height(44)
                .accessibilityText(c.name)
                .onClick(() => {
                  this.colour = i;
                  this.choosing = false;
                })
              }, (c: PenColour, i: number) => c.name + '/' + (i == this.colour))
            }
            .width('100%')
            .justifyContent(FlexAlign.End)
            .padding({ left: 8, right: 8, bottom: 6 })
          }
        }
        .backgroundColor(Palette.ground)
        .border({ width: { bottom: 1 }, color: Palette.raised })
        .opacity(1 - Math.min(Math.abs(this.pull) / 260, 1))
        Stack() {
          Column().width('100%').height('100%').backgroundColor(Color.Black)
            .opacity(1 - 0.75 * Math.min(Math.abs(this.pull) / 260, 1))
          if (this.picture !== null && this.fitWidth > 0) {
            Stack() {
              Image(this.picture).width(this.fitWidth).height(this.fitHeight).objectFit(ImageFit.Fill).draggable(false)
              Canvas(this.context)
                .width(this.fitWidth)
                .height(this.fitHeight)
                .onReady(() => this.redraw())
                .onAreaChange(() => this.redraw())
                .onTouch((e: TouchEvent) => this.touched(e))
            }
            .width(this.fitWidth)
            .height(this.fitHeight)
            .scale({ x: this.zoom * (1 - Math.min(Math.abs(this.pull) / 1600, 0.12)), y: this.zoom * (1 - Math.min(Math.abs(this.pull) / 1600, 0.12)) })
            .translate({ x: this.x, y: this.y + this.pull })
          } else {
            LoadingProgress().width(32).height(32).color(Color.White)
          }
        }
        .layoutWeight(1)
        .width('100%')
        // a zoomed picture stops at the bars
        .clip(true)
        .accessibilityText('Picture')
        .accessibilityDescription(this.lines == 0 ? '' : this.lines == 1 ? '1 line drawn' : this.lines + ' lines drawn')
        .onAreaChange((_old: Area, now: Area) => {
          this.spaceWidth = now.width as number;
          this.spaceHeight = now.height as number;
          this.fit();
        })
        // pen off: zoomed in, a drag moves the picture; not zoomed, a drag up or down takes it away and closes
        // it, and springs back when it was not far enough. Pen on, the finger draws instead
        .gesture(GestureGroup(GestureMode.Parallel,
          PinchGesture()
            .onActionUpdate((e: GestureEvent) => {
              if (!this.penOn) {
                this.zoom = Math.min(Math.max(this.settled * e.scale, 1), 6);
              }
            })
            .onActionEnd(() => {
              this.settled = this.zoom;
              if (this.zoom <= 1) {
                this.getUIContext().animateTo({ duration: 220, curve: Curve.EaseOut }, () => this.zoomTo(1));
              }
            }),
          PanGesture({ direction: this.zoom > 1 ? PanDirection.All : PanDirection.Vertical, distance: 12 })
            .onActionUpdate((e: GestureEvent) => {
              if (this.penOn) {
                return;
              }
              if (this.zoom > 1) {
                this.x = this.restX + e.offsetX;
                this.y = this.restY + e.offsetY;
              } else {
                this.pull = e.offsetY;
              }
            })
            .onActionEnd((e: GestureEvent) => {
              if (this.penOn) {
                return;
              }
              if (this.zoom > 1) {
                this.restX = this.x;
                this.restY = this.y;
                return;
              }
              if (Math.abs(this.pull) > 110 || Math.abs(e.velocityY) > 800) {
                this.close();
              } else {
                this.getUIContext().animateTo({ duration: 220, curve: Curve.EaseOut }, () => {
                  this.pull = 0;
                });
              }
            }),
          TapGesture({ count: 2 }).onAction(() => {
            if (!this.penOn) {
              this.getUIContext().animateTo({ duration: 220, curve: Curve.EaseOut }, () => this.zoomTo(this.zoom > 1 ? 1 : 2.5));
            }
          })
        ))
        if (this.reply !== null) {
          ViewerReplyBar({ radio: this.radio, m: this.reply, count: 0, shown: 0, start: (way: ReplyWay) => this.send(way) })
            .opacity(1 - Math.min(Math.abs(this.pull) / 260, 1))
        }
      }
      .width('100%')
      .height('100%')
    }
  }
}
