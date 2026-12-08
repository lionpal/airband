// A new client added from one he already has (Joining.swift): the code one device shows, the question the other
// asks, and the computers taking it. Every word and every rule is the core's (`JoinView`): these screens draw what it
// says, its stage choosing only the layout, and check that the owner is here before a yes the core says needs it.
import { ClientRow, ClientsView, Disconnect, JoinComputer, JoinQr, JoinStage, JoinView, Role } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { Glyph } from './Marks';

/**
 * The code to scan, drawn from the core's squares: black on white, with a quiet margin of four squares, each square
 * on whole pixels so a camera reads its edges.
 */
@ComponentV2
export struct JoinQR {
  @Param qr: JoinQr | null = null;
  private settings: RenderingContextSettings = new RenderingContextSettings(true);
  private canvas: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings);

  draw(): void {
    const qr = this.qr;
    if (qr === null) {
      return;
    }
    const c = this.canvas;
    const side = Math.min(c.width, c.height);
    const count = qr.size;
    const cell = Math.max(1, Math.floor(side / (count + 8)));
    const drawn = cell * count;
    const x0 = Math.floor((c.width - drawn) / 2);
    const y0 = Math.floor((c.height - drawn) / 2);
    c.fillStyle = '#FFFFFF';
    c.fillRect(0, 0, c.width, c.height);
    c.fillStyle = '#000000';
    for (let row = 0; row < count; row++) {
      for (let column = 0; column < count; column++) {
        if (qr.dots[row * count + column]) {
          c.fillRect(x0 + column * cell, y0 + row * cell, cell, cell);
        }
      }
    }
  }

  build() {
    Canvas(this.canvas)
      .width('100%')
      .aspectRatio(1)
      .constraintSize({ maxWidth: 340 })
      .borderRadius(12)
      .onReady(() => this.draw())
  }
}

/**
 * An adding as the core says it stands: its words, the code to scan or to compare, his computers as they take it,
 * and the core's buttons. `closed` is called once it has been cancelled or closed here.
 */
@ComponentV2
export struct JoinPanel {
  @Param radio: Radio | null = null;
  @Param view: JoinView | null = null;
  @Param cancelWhileShowing: boolean = true;
  @Event closed: () => void = () => {};
  @Local copied: boolean = false;

  say(): void {
    const r = this.radio!;
    const yes = () => {
      r.desk.joinYes();
      r.refresh();
    };
    if (this.view!.owner) {
      Platform.owner(Words.join.ownerAdd, (ok: boolean) => {
        if (ok) {
          yes();
        }
      });
    } else {
      yes();
    }
  }

  cancel(): void {
    this.radio!.desk.joinCancel();
    this.radio!.refresh();
    this.closed();
  }

  over(): boolean {
    return this.view !== null && (this.view.stage == JoinStage.Done || this.view.stage == JoinStage.Failed);
  }

  @Builder
  big(words: string, tap: () => void) {
    Text(words).fontSize(18).fontFamily(Inter.semibold).fontColor(Palette.ground).textAlign(TextAlign.Center)
      .width('100%').height(56).margin({ top: 8 }).borderRadius(18).backgroundColor(Palette.ink)
      .onClick(tap)
  }

  @Builder
  small(words: string, tap: () => void) {
    Text(words).fontSize(15).fontFamily(Inter.medium).fontColor(Palette.quiet).textAlign(TextAlign.Center)
      .width('100%').height(36)
      .onClick(tap)
  }

  build() {
    if (this.view !== null) {
      Column({ space: 18 }) {
        Text(this.view.title).fontSize(30).fontFamily(Inter.bold).fontColor(Palette.ink).letterSpacing(-0.6).lineHeight(36)
        if (this.view.body.length > 0) {
          Text(this.view.body).fontSize(16).fontFamily(Inter.regular).fontColor(Palette.soft)
        }
        if (this.view.qr !== null) {
          Row() {
            JoinQR({ qr: this.view.qr })
          }
          .width('100%')
          .justifyContent(FlexAlign.Center)
          .padding({ top: 6, bottom: 6 })
        }
        if (this.view.link !== null && this.view.copy !== null) {
          Row({ space: 8 }) {
            Glyph(this.copied ? $r('app.media.ic_check') : $r('app.media.ic_copy'), 16, Palette.ink)
            Text(this.copied ? Words.join.copied : this.view.copy).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink)
          }
          .width('100%')
          .height(44)
          .justifyContent(FlexAlign.Center)
          .borderRadius(12)
          .backgroundColor(Palette.raised)
          .onClick(() => {
            Platform.copy(this.view!.link!);
            this.copied = true;
          })
        }
        if (this.view.code !== null) {
          Text(this.view.code)
            .fontSize(44)
            .fontFamily('monospace')
            .fontWeight(FontWeight.Medium)
            .fontColor(Palette.ink)
            .textAlign(TextAlign.Center)
            .width('100%')
            .padding({ top: 16, bottom: 16 })
            .backgroundColor(Palette.card)
            .borderRadius(16)
            .border({ width: 1, color: Palette.raised, radius: 16 })
        }
        if (this.view.stage == JoinStage.Working && this.view.computers.length == 0) {
          Row({ space: 10 }) {
            LoadingProgress().width(18).height(18).color(Palette.soft)
            Text(Words.join.asking).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
          }
        }
        if (this.view.computers.length > 0) {
          Column({ space: 10 }) {
            ForEach(this.view.computers, (c: JoinComputer) => {
              Row({ space: 10 }) {
                Glyph(c.added ? $r('app.media.ic_check_circle') : $r('app.media.ic_circle'), 20,
                  c.added ? Palette.signal : Palette.quiet)
                Text(c.name).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink).layoutWeight(1)
                Text(c.state).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet)
              }
              .width('100%')
            }, (c: JoinComputer) => c.name + c.state)
          }
          .width('100%')
          .padding(16)
          .borderRadius(16)
          .backgroundColor(Palette.card)
        }
        // the buttons, as the first run's: the main one, and the other under it as its Back
        if (this.view.yes !== null) {
          this.big(this.view.yes, () => this.say())
          this.small(this.view.no, () => this.cancel())
        } else if (this.over()) {
          this.big(this.view.no, () => this.cancel())
        } else if (this.cancelWhileShowing || this.view.stage != JoinStage.Showing) {
          this.small(this.view.no, () => this.cancel())
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
    }
  }
}

/** An adding drawn as a page of its own, at the first run's sizes, with the core's view as it stands now. */
@ComponentV2
export struct JoinPage {
  @Param radio: Radio | null = null;
  @Param hold: boolean = true;
  @Event closed: () => void = () => {};

  aboutToAppear(): void {
    if (this.hold && this.radio !== null) {
      this.radio.joinHeld++;
    }
  }

  aboutToDisappear(): void {
    if (this.hold && this.radio !== null) {
      this.radio.joinHeld--;
    }
  }

  build() {
    if (this.radio !== null && this.radio.join !== null) {
      Scroll() {
        Column() {
          JoinPanel({ radio: this.radio, view: this.radio.join, closed: () => this.closed() })
        }
        .padding({ left: 24, right: 24, top: 24, bottom: 16 })
      }
      .width('100%')
      .height('100%')
      .align(Alignment.Top)
      .backgroundColor(Palette.ground)
    }
  }
}

/**
 * A code shown here, as the new device (`Joiner`) or as the one inviting it (`Inviter`): asked of the core when this
 * appears, and cancelled when it goes. `closable`: Cancel or Done close it; otherwise a new code is shown in place of
 * one that ended.
 */
@ComponentV2
export struct JoinShow {
  @Param radio: Radio | null = null;
  @Param role: Role = Role.Joiner;
  @Param closable: boolean = false;
  @Event closed: () => void = () => {};

  start(): void {
    this.radio!.desk.joinShow(this.role);
    this.radio!.refresh();
  }

  aboutToAppear(): void {
    this.radio!.joinHeld++;
    if (this.radio!.join === null) {
      this.start();
    }
  }

  aboutToDisappear(): void {
    this.radio!.joinHeld--;
    this.radio!.desk.joinCancel();
    this.radio!.refresh();
  }

  build() {
    if (this.radio !== null) {
      if (this.radio.join === null) {
        Stack() {
          LoadingProgress().width(24).height(24).color(Palette.soft)
        }
        .width('100%')
        .height(320)
      } else {
        JoinPanel({
          radio: this.radio, view: this.radio.join, cancelWhileShowing: this.closable, closed: () => {
            if (this.closable) {
              this.closed();
            } else {
              this.start();
            }
          }
        })
      }
    }
  }
}

/**
 * Settings, Clients: every client paired with his computers, this one first, each with Disconnect but this one.
 * Asked of each computer as the page opens.
 */
@ComponentV2
export struct ClientsPage {
  @Param radio: Radio | null = null;
  @Local list: ClientsView | null = null;
  @Local loading: boolean = false;
  @Local busy: string | null = null;
  @Local said: string | null = null;

  aboutToAppear(): void {
    this.load();
  }

  load(): void {
    this.loading = true;
    this.radio!.desk.clientsAsync().then((got: ClientsView) => {
      this.list = got;
      this.loading = false;
    }).catch(() => {
      this.loading = false;
    });
  }

  disconnect(row: ClientRow, d: Disconnect): void {
    const go = () => {
      this.busy = row.id;
      this.radio!.desk.disconnectClientAsync(row.id).then((words: string) => {
        this.said = words;
        this.busy = null;
        this.load();
      }).catch(() => {
        this.busy = null;
      });
    };
    if (d.owner) {
      Platform.owner(Words.join.ownerDisconnect, (ok: boolean) => {
        if (ok) {
          go();
        }
      });
    } else {
      go();
    }
  }

  ask(row: ClientRow): void {
    const d = row.disconnect;
    if (d === null) {
      return;
    }
    AlertDialog.show({
      title: d.title,
      message: d.message,
      backgroundColor: Palette.card,
      primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => {} },
      secondaryButton: { value: d.confirm, fontColor: Palette.red, action: () => this.disconnect(row, d) }
    });
  }

  build() {
    Scroll() {
      Column({ space: 14 }) {
        Row() {
          Blank()
          if (this.loading) {
            LoadingProgress().width(20).height(20).color(Palette.soft)
          } else {
            Stack() {
              Glyph($r('app.media.ic_refresh'), 24, Palette.signal)
            }
            .onClick(() => this.load())
          }
        }
        .width('100%')
        if (this.list !== null) {
          if (this.list.rows.length == 0) {
            Text(this.list.empty).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.quiet).padding({ left: 6, right: 6 })
          }
          ForEach(this.list.rows, (r: ClientRow) => {
            Row({ space: 14 }) {
              Glyph(r.icon == 'phone' ? $r('app.media.ic_phone') : $r('app.media.ic_computer'), 26, Palette.soft)
              Column({ space: 3 }) {
                Text(r.name).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
                Text([r.kind, r.computers].filter((s) => s.length > 0).join(' · '))
                  .fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet)
                if (r.seen.length > 0) {
                  Text(r.seen).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet)
                }
              }
              .layoutWeight(1)
              .alignItems(HorizontalAlign.Start)
              if (this.busy == r.id) {
                LoadingProgress().width(20).height(20).color(Palette.soft)
              } else if (r.disconnect !== null) {
                Text(r.disconnect.button).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.red)
                  .onClick(() => {
                    if (this.busy === null) {
                      this.ask(r);
                    }
                  })
              }
            }
            .width('100%')
            .padding(16)
            .borderRadius(20)
            .backgroundColor(Palette.card)
            .border({ width: 1, color: r.you ? alpha(Palette.signal, 0.45) : Color.Transparent, radius: 20 })
          }, (r: ClientRow) => r.id)
          if (this.list.note !== null) {
            Text(this.list.note).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.quiet).padding({ left: 6, right: 6 })
          }
        }
        if (this.said !== null) {
          Text(this.said).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft).padding({ left: 6, right: 6 })
        }
      }
      .padding(16)
    }
    .width('100%')
    .height('100%')
    .align(Alignment.Top)
  }
}
