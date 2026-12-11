// The pictures that go with a message, and the files of his that have none (Pictures.swift's PictureStrip and
// PictureViewer, AttachTray.swift's SentFiles; Media.kt on Android). A picture of his own shows from the phone's
// copy (`onPhone`) the moment he sends it; any other is fetched from his computer once, off the screen's way, and
// kept as a file. A video shows as its first frame in the row and plays full screen, from the file the core says.

import { photoAccessHelper } from '@kit.MediaLibraryKit';
import { fileIo, fileUri } from '@kit.CoreFileKit';
import {
  ChatFile, ChatMessage, ChatPicture, ChatVideo, DeskVideo, DeskVideo_Failed, DeskVideo_Here, DeskVideo_Loading,
  NoteLevel
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Viewing, attachDrawn, attachPicture, markUp } from '../core/Attach';
import { Palette, Inter, alpha } from '../core/Theme';
import { Glyph } from './Marks';
import { MarkupScreen } from './Markup';
import { ReplyWay, ViewerGlyph, ViewerReplyBar } from './Viewer';

/** "1:05": a video's length, or where in it the player is. */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(isFinite(seconds) ? seconds : 0));
  const rest = s % 60;
  return Math.floor(s / 60) + ':' + (rest < 10 ? '0' : '') + rest;
}

/** The file of a picture on the phone to show it whole: his computer's copy once fetched, else the phone's own. */
function wholeFile(radio: Radio, p: ChatPicture): string | null {
  const got = radio.pictureFiles.get(p.id);
  return got !== undefined ? got : p.onPhone;
}

/** A row of a message's pictures, each this tall and as wide as it is shaped; a tap shows it whole. */
@ComponentV2
export struct PictureStrip {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @Param tall: number = 120;

  path(p: ChatPicture): string | null {
    if (p.onPhone !== null) {
      return p.onPhone;
    }
    const got = this.radio!.pictureFiles.get(p.id);
    return got === undefined ? null : got;
  }

  wide(p: ChatPicture): number {
    if (p.width <= 0 || p.height <= 0) {
      return this.tall;
    }
    return Math.min(this.tall * 2.2, Math.max(this.tall * 0.45, this.tall * p.width / p.height));
  }

  aboutToAppear(): void {
    if (this.radio !== null && this.m !== null) {
      for (const p of this.m.pictures) {
        if (p.onPhone === null) {
          this.radio.loadPicture(this.m, p);
        }
      }
    }
  }

  build() {
    if (this.radio !== null && this.m !== null && this.m.pictures.length > 0) {
      Scroll() {
        Row({ space: 6 }) {
          ForEach(this.m.pictures, (p: ChatPicture) => {
            Stack() {
              if (this.path(p) !== null) {
                Image('file://' + this.path(p)).width(this.wide(p)).height(this.tall).objectFit(ImageFit.Cover)
              } else {
                LoadingProgress().width(24).height(24).color(Palette.quiet)
              }
              // a video, once it is not on its way: a play mark in the middle
              if (p.video !== null && p.sent === null) {
                Stack() {
                  Glyph($r('app.media.ic_play'), 20, Color.White)
                }
                .width(36)
                .height(36)
                .borderRadius(18)
                .backgroundColor('#73000000')
              }
              // a video of his: how long it is
              if (p.seconds !== null) {
                Text(clock(p.seconds)).fontSize(11).fontFamily(Inter.semibold).fontColor(Color.White)
                  .padding({ left: 5, right: 5, top: 2, bottom: 2 }).borderRadius(8).backgroundColor('#80000000')
                  .position({ right: 5, bottom: 5 })
              }
              // on its way to his computer: how much has got there
              if (p.sent !== null && p.sent < 1) {
                Column().width(this.wide(p)).height(this.tall).backgroundColor(alpha(Palette.ground, 0.35))
                Progress({ value: Math.max(4, p.sent * 100), total: 100, type: ProgressType.Ring })
                  .width(28).height(28).color(Color.White).style({ strokeWidth: 3 })
              }
            }
            .width(this.wide(p))
            .height(this.tall)
            .borderRadius(14)
            .clip(true)
            .backgroundColor(Palette.raised)
            .accessibilityText(p.video === null ? 'Picture. Opens full screen.' : 'Video. Plays full screen.')
            .onClick(() => this.radio!.showPicture(new Viewing(this.m, p.id, null)))
          }, (p: ChatPicture) => p.id + '/' + (this.path(p) ?? '') + '/' + (p.sent ?? ''))
        }
      }
      .scrollable(ScrollDirection.Horizontal)
      .scrollBar(BarState.Off)
      .constraintSize({ maxWidth: '100%' })
    }
  }
}

function sizeWords(bytes: number): string {
  if (bytes < 1000) {
    return bytes + ' bytes';
  }
  if (bytes < 1000000) {
    return Math.floor(bytes / 1000) + ' KB';
  }
  return (bytes / 1000000).toFixed(1) + ' MB';
}

/** The files he sent that have no picture, each by its name and size. */
@ComponentV2
export struct SentFiles {
  @Param files: ChatFile[] = [];

  build() {
    Column({ space: 6 }) {
      ForEach(this.files, (f: ChatFile) => {
        Row({ space: 10 }) {
          Glyph($r('app.media.ic_file'), 22, Palette.soft)
          Column({ space: 2 }) {
            Text(f.name).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
            Text(sizeWords(f.bytes)).fontSize(13).fontFamily(Inter.medium).fontColor(alpha(Palette.ink, 0.6))
          }
          .alignItems(HorizontalAlign.Start)
        }
        .constraintSize({ maxWidth: 240 })
        .padding({ left: 12, right: 16, top: 10, bottom: 10 })
        .borderRadius(16)
        .backgroundColor(Palette.raised)
      }, (f: ChatFile, i: number) => i + '/' + f.name + '/' + (f.sent ?? ''))
    }
    .alignItems(HorizontalAlign.End)
  }
}

/**
 * The microphone or the keyboard under a picture: the picture in the tray as a photo, as he would pick it from his
 * photos (`drawn`, with his lines, when he drew; else the picture's file), the viewer closed, and the microphone
 * open or the box up. Nothing is sent until he sends. An agent's picture: his words answer its line, as a reply
 * to it does. One of his own: they go where his pick says.
 */
export function replyAbout(radio: Radio, m: ChatMessage, way: ReplyWay, path: string | null, drawn: ArrayBuffer | null): void {
  if (drawn !== null) {
    attachDrawn(radio, drawn, m.id);
  } else if (path !== null) {
    attachPicture(radio, path, m.id);
  }
  const re = m.his ? null : m.id;
  radio.showPicture(null);
  if (way == ReplyWay.Talk) {
    radio.talk(re);
  } else {
    if (re !== null) {
      radio.pick(re);
    }
    // once the viewer has gone: the box takes the keyboard only when nothing covers it
    setTimeout(() => {
      radio.typeNow = true;
    }, 400);
  }
}

/** How far a drag up or down has taken the picture away, from 0 to 1: the chat comes through as it goes. */
function awayOf(pull: number): number {
  return Math.min(Math.abs(pull) / 260, 1);
}

/** A picture shown whole: pinch or double-tap to zoom, drag to move around; a tap, or a swipe up or down, closes it. */
@ComponentV2
struct ZoomPage {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @Param p: ChatPicture | null = null;
  /** It is the page shown: once it is not, it is back to its whole size. */
  @Param current: boolean = false;
  @Event pulled: (by: number) => void = (by: number) => {};
  @Event zoomed: (on: boolean) => void = (on: boolean) => {};
  @Event close: () => void = () => {};
  @Local zoom: number = 1;
  @Local x: number = 0;
  @Local y: number = 0;
  @Local pull: number = 0;
  private settled: number = 1;
  private restX: number = 0;
  private restY: number = 0;

  aboutToAppear(): void {
    // full screen, his computer's copy is fetched too, even of one of his own
    if (this.radio !== null && this.m !== null && this.p !== null) {
      this.radio.loadPicture(this.m, this.p);
    }
  }

  @Monitor('current')
  currentChanged(): void {
    if (!this.current) {
      this.zoomTo(1);
    }
  }

  zoomTo(scale: number): void {
    this.zoom = scale;
    this.settled = scale;
    this.x = 0;
    this.y = 0;
    this.restX = 0;
    this.restY = 0;
    this.zoomed(scale > 1);
  }

  setPull(by: number): void {
    this.pull = by;
    this.pulled(by);
  }

  build() {
    if (this.radio !== null && this.p !== null) {
      Stack() {
        if (wholeFile(this.radio, this.p) !== null) {
          Image('file://' + wholeFile(this.radio, this.p)).width('100%').height('100%').objectFit(ImageFit.Contain)
            .draggable(false)
        } else {
          LoadingProgress().width(32).height(32).color(Palette.quiet)
        }
      }
      .width('100%')
      .height('100%')
      .scale({ x: this.zoom * (1 - Math.min(Math.abs(this.pull) / 1600, 0.12)), y: this.zoom * (1 - Math.min(Math.abs(this.pull) / 1600, 0.12)) })
      .translate({ x: this.x, y: this.y + this.pull })
      .accessibilityText('Picture')
      .gesture(GestureGroup(GestureMode.Parallel,
        PinchGesture()
          .onActionUpdate((e: GestureEvent) => {
            this.zoom = Math.min(Math.max(this.settled * e.scale, 1), 6);
          })
          .onActionEnd(() => {
            this.settled = this.zoom;
            if (this.zoom <= 1) {
              this.getUIContext().animateTo({ duration: 220, curve: Curve.EaseOut }, () => this.zoomTo(1));
            } else {
              this.zoomed(true);
            }
          }),
        // zoomed in, a drag moves the picture. Not zoomed, a drag up or down takes it away and closes the viewer;
        // a sideways one is the pages' own, to the next or previous picture
        PanGesture({ direction: this.zoom > 1 ? PanDirection.All : PanDirection.Vertical, distance: 12 })
          .onActionUpdate((e: GestureEvent) => {
            if (this.zoom > 1) {
              this.x = this.restX + e.offsetX;
              this.y = this.restY + e.offsetY;
            } else {
              this.setPull(e.offsetY);
            }
          })
          .onActionEnd((e: GestureEvent) => {
            if (this.zoom > 1) {
              this.restX = this.x;
              this.restY = this.y;
              return;
            }
            if (Math.abs(this.pull) > 110 || Math.abs(e.velocityY) > 800) {
              this.close();
            } else {
              this.getUIContext().animateTo({ duration: 220, curve: Curve.EaseOut }, () => this.setPull(0));
            }
          }),
        // a double tap zooms in or back out; one tap anywhere closes it, once it is not the first of two
        GestureGroup(GestureMode.Exclusive,
          TapGesture({ count: 2 }).onAction(() => {
            this.getUIContext().animateTo({ duration: 220, curve: Curve.EaseOut }, () => this.zoomTo(this.zoom > 1 ? 1 : 2.5));
          }),
          TapGesture({ count: 1 }).onAction(() => this.close())
        )
      ))
    }
  }
}

/**
 * A video, full screen: its first frame while the file is fetched from his computer, with how much has come, then
 * the video, playing from the start, with its sound as the phone plays sound. A tap plays or pauses it; below it,
 * the button that does the same and the bar to move through it. A swipe up or down closes the viewer.
 */
@ComponentV2
struct VideoPage {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @Param p: ChatPicture | null = null;
  @Param video: ChatVideo | null = null;
  /** It is the page he is on: only that one plays. */
  @Param current: boolean = false;
  @Event pulled: (by: number) => void = (by: number) => {};
  @Event close: () => void = () => {};
  @Local playing: boolean = false;
  /** Where in it the player is, and how long it is, in seconds. */
  @Local at: number = 0;
  @Local length: number = 0;
  @Local pull: number = 0;
  private scrubbing: boolean = false;
  private controller: VideoController = new VideoController();

  aboutToAppear(): void {
    this.length = this.p?.seconds ?? 0;
    this.open();
  }

  open(): void {
    if (this.radio !== null && this.m !== null && this.video !== null) {
      this.radio.desk.openVideo(this.m.id, this.video);
      this.radio.refresh();
    }
  }

  state(): DeskVideo | null {
    const v = this.radio!.view;
    if (v === null) {
      return null;
    }
    const s = v.videos.get(this.video!.id);
    return s === undefined ? null : s;
  }

  file(): string | null {
    const s = this.state();
    return s instanceof DeskVideo_Here ? (s as DeskVideo_Here).path : null;
  }

  @Monitor('current')
  currentChanged(): void {
    if (this.file() === null) {
      return;
    }
    if (this.current) {
      this.controller.start();
    } else {
      this.controller.pause();
    }
  }

  toggle(): void {
    if (this.file() === null) {
      return;
    }
    if (this.playing) {
      this.controller.pause();
    } else {
      this.controller.start();
    }
  }

  setPull(by: number): void {
    this.pull = by;
    this.pulled(by);
  }

  @Builder
  waiting() {
    if (this.state() instanceof DeskVideo_Loading) {
      Stack() {
        Progress({ value: 100, total: 100, type: ProgressType.Ring }).width(44).height(44).color(alpha(Palette.ink, 0.3))
          .style({ strokeWidth: 3 })
        Progress({ value: Math.max(4, (this.state() as DeskVideo_Loading).got * 100), total: 100, type: ProgressType.Ring })
          .width(44).height(44).color(Color.White).backgroundColor(Color.Transparent).style({ strokeWidth: 3 })
      }
      .accessibilityText('Loading the video')
    } else if (this.state() instanceof DeskVideo_Failed) {
      Column({ space: 10 }) {
        Text((this.state() as DeskVideo_Failed).why).fontSize(14).fontFamily(Inter.regular).fontColor(Color.White)
          .textAlign(TextAlign.Center)
        Text('Try again').fontSize(15).fontFamily(Inter.semibold).fontColor(Color.White)
          .onClick(() => this.open())
      }
      .padding(16)
      .margin({ left: 32, right: 32 })
      .borderRadius(14)
      .backgroundColor('#99000000')
    }
  }

  build() {
    if (this.radio !== null && this.p !== null && this.video !== null) {
      Stack({ alignContent: Alignment.Bottom }) {
        Stack() {
          if (this.file() !== null) {
            Video({ src: fileUri.getUriFromPath(this.file()!), controller: this.controller })
              .width('100%')
              .height('100%')
              .controls(false)
              .autoPlay(this.current)
              .objectFit(ImageFit.Contain)
              .onPrepared((e: PreparedInfo) => {
                if (e.duration > 0) {
                  this.length = e.duration;
                }
              })
              .onUpdate((e: PlaybackInfo) => {
                if (!this.scrubbing) {
                  this.at = Math.max(0, e.time);
                }
              })
              .onStart(() => {
                this.playing = true;
              })
              .onPause(() => {
                this.playing = false;
              })
              // at its end it waits at the start, to play again
              .onFinish(() => {
                this.playing = false;
                this.at = 0;
                this.controller.setCurrentTime(0, SeekMode.Accurate);
              })
              .onError(() => this.radio!.tell('The video couldn’t be played.', NoteLevel.Error))
          } else {
            if (wholeFile(this.radio, this.p) !== null) {
              Image('file://' + wholeFile(this.radio, this.p)).width('100%').height('100%').objectFit(ImageFit.Contain)
                .draggable(false)
            }
            this.waiting()
          }
        }
        .width('100%')
        .height('100%')
        .scale({ x: 1 - Math.min(Math.abs(this.pull) / 1600, 0.12), y: 1 - Math.min(Math.abs(this.pull) / 1600, 0.12) })
        .translate({ y: this.pull })
        .gesture(GestureGroup(GestureMode.Parallel,
          // a drag up or down takes it away and closes the viewer; a sideways one is the pages'
          PanGesture({ direction: PanDirection.Vertical, distance: 12 })
            .onActionUpdate((e: GestureEvent) => this.setPull(e.offsetY))
            .onActionEnd((e: GestureEvent) => {
              if (Math.abs(this.pull) > 110 || Math.abs(e.velocityY) > 800) {
                this.close();
              } else {
                this.getUIContext().animateTo({ duration: 220, curve: Curve.EaseOut }, () => this.setPull(0));
              }
            }),
          TapGesture().onAction(() => this.toggle())
        ))
        if (this.file() !== null) {
          Row({ space: 12 }) {
            Stack() {
              if (this.playing) {
                Glyph($r('app.media.ic_pause'), 22, Color.White)
              } else {
                Glyph($r('app.media.ic_play'), 22, Color.White)
              }
            }
            .width(44)
            .height(44)
            .accessibilityText(this.playing ? 'Pause' : 'Play')
            .onClick(() => this.toggle())
            Text(clock(this.at)).fontSize(12).fontFamily(Inter.medium).fontColor(alpha('#FFFFFF', 0.8))
            Slider({ value: this.at, min: 0, max: Math.max(this.length, 0.1), step: 0.1 })
              .layoutWeight(1)
              .selectedColor(Color.White)
              .trackColor(alpha('#FFFFFF', 0.3))
              .blockColor(Color.White)
              .onChange((value: number, mode: SliderChangeMode) => {
                this.scrubbing = mode != SliderChangeMode.End;
                this.at = value;
                this.controller.setCurrentTime(value, SeekMode.Accurate);
              })
            Text(clock(this.length)).fontSize(12).fontFamily(Inter.medium).fontColor(alpha('#FFFFFF', 0.8))
          }
          .width('100%')
          .padding({ left: 16, right: 16, bottom: 12 })
          .opacity(1 - awayOf(this.pull))
        }
      }
      .width('100%')
      .height('100%')
    }
  }
}

/**
 * Full screen: swipe between a message's pictures, pinch or double-tap to zoom, drag to move around; a tap, or a
 * swipe up or down, closes it. Its buttons are in bars of their own above and below the picture, never over it: a
 * screenshot has buttons of its own. Above, Close and the pen; below, the microphone and the keyboard, each of
 * which puts the picture (with his lines, when he drew) in the tray and starts his message about it.
 */
@ComponentV2
struct PictureViewer {
  @Param radio: Radio | null = null;
  @Param m: ChatMessage | null = null;
  @Param start: string = '';
  @Local index: number = 0;
  /** How far he has dragged the picture away, up or down. */
  @Local pull: number = 0;
  @Local zoomed: boolean = false;
  /** The file of the picture he is drawing on, once he turned the pen on. */
  @Local marking: string | null = null;

  aboutToAppear(): void {
    const at = this.m!.pictures.findIndex(p => p.id == this.start);
    this.index = Math.max(0, at);
  }

  shownPicture(): ChatPicture | null {
    const ps = this.m!.pictures;
    return this.index < ps.length ? ps[this.index] : null;
  }

  /** The picture shown, when it is a picture (not a video) the phone has a file of: to draw on. */
  drawable(): string | null {
    const p = this.shownPicture();
    if (p === null || p.video !== null) {
      return null;
    }
    return wholeFile(this.radio!, p);
  }

  savePath(): string | null {
    const video = this.shownPicture()?.video;
    if (!video) return this.drawable();
    const state = this.radio!.view?.videos.get(video.id);
    return state instanceof DeskVideo_Here ? state.path : null;
  }

  async save(): Promise<void> {
    const path = this.savePath();
    if (path === null) return;
    const video = this.shownPicture()?.video != null;
    const config: photoAccessHelper.PhotoCreationConfig = {
      fileNameExtension: video ? 'mp4' : 'jpg',
      photoType: video ? photoAccessHelper.PhotoType.VIDEO : photoAccessHelper.PhotoType.IMAGE
    };
    try {
      const helper = photoAccessHelper.getPhotoAccessHelper(this.radio!.abilityContext());
      const uris = await helper.showAssetsCreationDialog([fileUri.getUriFromPath(path)], [config]);
      if (uris.length === 0) return;
      const target = await fileIo.open(uris[0], fileIo.OpenMode.WRITE_ONLY);
      try {
        await fileIo.copyFile(path, target.fd);
      } finally {
        await fileIo.close(target);
      }
    } catch (e) {
      this.radio!.tell('The file could not be saved.', NoteLevel.Error);
    }
  }

  close(): void {
    this.radio!.showPicture(null);
  }

  build() {
    if (this.radio !== null && this.m !== null) {
      if (this.marking !== null) {
        // with the pen on: that picture alone, drawn on; Done puts the picture with his lines in the tray
        MarkupScreen({
          radio: this.radio,
          path: this.marking,
          drawing: true,
          reply: this.m,
          close: () => this.close(),
          done: (drawn: ArrayBuffer) => attachDrawn(this.radio!, drawn, this.m!.id),
          replied: (way: ReplyWay, drawn: ArrayBuffer | null) => replyAbout(this.radio!, this.m!, way, this.marking, drawn)
        })
      } else {
        Column() {
          // Close on the left, the picture's tools on the right
          Row({ space: 6 }) {
            Stack() {
              ViewerGlyph($r('app.media.ic_close'), false)
            }
            .accessibilityText('Close')
            .onClick(() => this.close())
            Blank()
            if (this.savePath() !== null) {
              Button('Save').onClick(() => { this.save(); })
            }
            if (this.drawable() !== null) {
              Stack() {
                ViewerGlyph($r('app.media.ic_draw'), false)
              }
              .accessibilityText('Draw')
              .onClick(() => {
                this.marking = this.drawable();
              })
            }
          }
          .width('100%')
          .padding({ left: 8, right: 8, top: 2, bottom: 2 })
          .backgroundColor(Palette.ground)
          .border({ width: { bottom: 1 }, color: Palette.raised })
          .opacity(1 - awayOf(this.pull))
          Stack() {
            Column().width('100%').height('100%').backgroundColor(Color.Black).opacity(1 - 0.75 * awayOf(this.pull))
            Swiper() {
              ForEach(this.m.pictures, (p: ChatPicture, i: number) => {
                Stack() {
                  // the one shown and those either side, ready to slide in; the rest wait
                  if (Math.abs(i - this.index) <= 1) {
                    if (p.video !== null) {
                      VideoPage({
                        radio: this.radio, m: this.m, p: p, video: p.video, current: i == this.index,
                        pulled: (by: number) => {
                          this.pull = by;
                        },
                        close: () => this.close()
                      })
                    } else {
                      ZoomPage({
                        radio: this.radio, m: this.m, p: p, current: i == this.index,
                        pulled: (by: number) => {
                          this.pull = by;
                        },
                        zoomed: (on: boolean) => {
                          this.zoomed = on;
                        },
                        close: () => this.close()
                      })
                    }
                  }
                }
                .width('100%')
                .height('100%')
              }, (p: ChatPicture) => p.id)
            }
            .width('100%')
            .height('100%')
            .index(this.index)
            .loop(false)
            .indicator(false)
            .disableSwipe(this.zoomed || this.pull != 0)
            .onChange((i: number) => {
              this.index = i;
              this.zoomed = false;
            })
          }
          .layoutWeight(1)
          .width('100%')
          // the pages beside the one shown, and a zoomed picture, stop at the bars
          .clip(true)
          ViewerReplyBar({
            radio: this.radio, m: this.m, count: this.m.pictures.length, shown: this.index,
            start: (way: ReplyWay) => replyAbout(this.radio!, this.m!, way, this.drawable(), null)
          })
            .opacity(1 - awayOf(this.pull))
        }
        .width('100%')
        .height('100%')
      }
    }
  }
}

/** What is shown whole over everything: a message's pictures, or a photo in the tray to draw on. */
@ComponentV2
export struct PictureWhole {
  @Param radio: Radio | null = null;

  build() {
    if (this.radio !== null && this.radio.pictureShown !== null) {
      if (this.radio.pictureShown.item !== null) {
        if (this.radio.pictureShown.item.made !== null) {
          MarkupScreen({
            radio: this.radio,
            path: this.radio.pictureShown.item.made,
            drawing: false,
            reply: null,
            close: () => this.radio!.showPicture(null),
            done: (drawn: ArrayBuffer) => markUp(this.radio!, this.radio!.pictureShown!.item!, drawn)
          })
        }
      } else if (this.radio.pictureShown.m !== null) {
        PictureViewer({ radio: this.radio, m: this.radio.pictureShown.m, start: this.radio.pictureShown.start })
      }
    }
  }
}
