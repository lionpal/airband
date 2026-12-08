// What he has attached, above the bar (AttachTray.swift; Attach.kt's Tray on Android), and what attaches it: the
// + panel's row of recent photos and its two tiles, and the button that takes the place of reading aloud while he
// talks.

import { Radio } from '../core/Radio';
import { TrayItem, Viewing, pickFiles, pickPhotos, removeFromTray } from '../core/Attach';
import { watchClipboard } from '../core/Clipboard';
import { DeskUpload, NoteLevel, UploadState } from '../core/airband_radio';
import { Palette, Inter, Words, alpha } from '../core/Theme';
import { Glyph, frosted } from './Marks';
import { RecentStrip } from './Recent';

/** His photos and videos from the system's picker, with what he picks added to what he is about to say. */
function openPhotos(radio: Radio, done: () => void): void {
  pickPhotos(radio).then((picked) => {
    if (picked) {
      done();
    }
  }).catch(() => radio.tell('The photos couldn’t be opened.', NoteLevel.Error));
}

/**
 * What the + panel offers to attach: his recent photos in a row (the camera at its start), then two tiles side by
 * side, his whole library and any file.
 */
@ComponentV2
export struct AttachTiles {
  @Param radio: Radio | null = null;
  @Event done: () => void = () => {};

  @Builder
  tile(icon: Resource, name: string, tap: () => void) {
    Row({ space: 10 }) {
      Glyph(icon, 22, Palette.ink)
      Text(name).fontSize(16).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
    }
    .layoutWeight(1)
    .height(54)
    .padding({ left: 16, right: 16 })
    .borderRadius(16)
    .backgroundColor(Palette.raised)
    .onClick(tap)
  }

  build() {
    Column({ space: 8 }) {
      RecentStrip({ radio: this.radio, done: () => this.done() })
      Row({ space: 8 }) {
        this.tile($r('app.media.ic_photo'), Words.composer.photoOrVideo, () => openPhotos(this.radio!, () => this.done()))
        this.tile($r('app.media.ic_file'), Words.composer.file, () => {
          pickFiles(this.radio!).then((picked) => {
            if (picked) {
              this.done();
            }
          }).catch(() => this.radio!.tell('The files couldn’t be opened.', NoteLevel.Error));
        })
      }
      .width('100%')
    }
    .width('100%')
  }
}

/**
 * A round button that opens the photo picker and nothing else: for adding to what he is saying while the
 * microphone is open, in the place of reading aloud.
 */
@ComponentV2
export struct AttachButton {
  @Param radio: Radio | null = null;

  build() {
    Stack() {
      Stack() {
        Glyph($r('app.media.ic_photo'), 22, Palette.ink)
      }
      .width(56)
      .height(56)
      .borderRadius(28)
      .backgroundColor(frosted(0.5))
      .accessibilityText('Attach a photo or a video')
      .onClick(() => openPhotos(this.radio!, () => {}))
    }
    .width(96)
    .height(112)
  }
}

/** A long name cut in the middle, so its ending (what kind of file it is) still shows. */
function middle(name: string): string {
  const most = 22;
  return name.length <= most ? name : name.substring(0, most / 2 - 1) + '…' + name.substring(name.length - most / 2);
}

function sizeWords(bytes: number): string {
  if (bytes < 0) {
    return '';
  }
  if (bytes < 1000) {
    return bytes + ' bytes';
  }
  if (bytes < 1000000) {
    return Math.floor(bytes / 1000) + ' KB';
  }
  return (bytes / 1000000).toFixed(1) + ' MB';
}

/**
 * What he has attached, above the bar: each with its picture, how far it has got, and a cross to take it off.
 * When they are all there and he is neither talking nor typing, an arrow sends them with nothing said.
 */
@ComponentV2
export struct Tray {
  @Param radio: Radio | null = null;
  @Param sends: boolean = false;

  // the bar is always there: what the clipboard holds is watched from here, for the paste button
  aboutToAppear(): void {
    if (this.radio !== null) {
      watchClipboard(this.radio);
    }
  }

  upload(item: TrayItem): DeskUpload | null {
    const v = this.radio!.view;
    if (v === null) {
      return null;
    }
    const found = v.uploads.find(u => u.id == item.id);
    return found === undefined ? null : found;
  }

  ready(): boolean {
    return this.radio!.tray.every(t => this.upload(t)?.state == UploadState.Ready);
  }

  /** How far one has got, over it: a fraction while it goes, a mark when it did not. Nothing once it is there. */
  @Builder
  progress(item: TrayItem) {
    if (this.upload(item)?.state == UploadState.Ready) {
      // there
    } else if (item.why !== null || this.upload(item)?.state == UploadState.Failed) {
      Text('!').fontSize(20).fontFamily(Inter.bold).fontColor(Palette.ask)
    } else if (this.upload(item)?.part !== null && this.upload(item)?.part !== undefined) {
      Progress({ value: Math.max(4, (this.upload(item)!.part as number) * 100), total: 100, type: ProgressType.Ring })
        .width(30).height(30).color(Color.White).style({ strokeWidth: 3 })
    } else {
      LoadingProgress().width(26).height(26).color(Color.White)
    }
  }

  @Builder
  photo(item: TrayItem) {
    Stack() {
      if (item.thumb !== null) {
        Image(item.thumb).width(68).height(68).objectFit(ImageFit.Cover)
      }
      // dimmed until it has arrived, with how far over it
      if (this.upload(item)?.state != UploadState.Ready) {
        Column().width(68).height(68).backgroundColor(alpha(Palette.ground, 0.45))
        this.progress(item)
      } else if (item.video) {
        Glyph($r('app.media.ic_play'), 22, Color.White)
      }
    }
    .width(68)
    .height(68)
    .borderRadius(16)
    .clip(true)
    .backgroundColor(Palette.raised)
  }

  @Builder
  file(item: TrayItem) {
    Row({ space: 10 }) {
      Stack() {
        if (this.upload(item)?.state == UploadState.Ready) {
          Glyph($r('app.media.ic_file'), 24, Palette.soft)
        } else {
          Glyph($r('app.media.ic_file'), 24, alpha(Palette.soft, 0.35))
          this.progress(item)
        }
      }
      .width(30)
      .height(30)
      Column({ space: 2 }) {
        Text(middle(item.name)).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(item.why ?? sizeWords(item.bytes)).fontSize(13).fontFamily(Inter.medium)
          .fontColor(alpha(Palette.ink, 0.6)).maxLines(1)
      }
      .alignItems(HorizontalAlign.Start)
    }
    .constraintSize({ maxWidth: 220, minHeight: 68 })
    .padding({ left: 12, right: 18 })
    .borderRadius(16)
    .backgroundColor(Palette.raised)
  }

  build() {
    if (this.radio !== null && this.radio.tray.length > 0) {
      Row() {
        Scroll() {
          Row({ space: 14 }) {
            ForEach(this.radio.tray, (item: TrayItem) => {
              Stack({ alignContent: Alignment.TopEnd }) {
                if (item.photo || item.video) {
                  this.photo(item)
                } else {
                  this.file(item)
                }
                // the cross that takes it off
                Stack() {
                  Row().width(11).height(2).borderRadius(1).backgroundColor(Palette.ink).rotate({ angle: 45 })
                  Row().width(11).height(2).borderRadius(1).backgroundColor(Palette.ink).rotate({ angle: -45 })
                }
                .width(24)
                .height(24)
                .borderRadius(12)
                .backgroundColor(Palette.raised)
                .border({ width: 2, color: Palette.ground })
                .offset({ x: 8, y: -8 })
                .accessibilityText('Remove')
                .onClick(() => removeFromTray(this.radio!, item))
              }
              // one that did not go says why; a photo opens to be seen whole and drawn on
              .onClick(() => {
                const why = item.why ?? this.upload(item)?.why ?? null;
                if (why !== null) {
                  this.radio!.tell(why, NoteLevel.Error);
                } else if (item.photo && item.made !== null) {
                  this.radio!.showPicture(new Viewing(null, '', item));
                }
              })
            }, (item: TrayItem) => item.id + '/' + (item.thumb !== null) + '/' + (item.why ?? '') + '/' +
              (this.upload(item)?.state ?? '') + '/' + (this.upload(item)?.part ?? ''))
          }
          .padding({ left: 16, right: 12, top: 12, bottom: 8 })
        }
        .scrollable(ScrollDirection.Horizontal)
        .scrollBar(BarState.Off)
        .layoutWeight(1)
        if (this.sends) {
          Stack() {
            Glyph($r('app.media.ic_arrow_up'), 22, Palette.ground)
          }
          .width(46)
          .height(46)
          .borderRadius(23)
          .margin({ right: 16 })
          .backgroundColor(this.ready() ? Palette.ink : Palette.raised)
          .accessibilityText('Send what is attached')
          .onClick(() => {
            if (this.ready()) {
              this.radio!.send('');
            }
          })
        }
      }
      .width('100%')
    }
  }
}
