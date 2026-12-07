// The pictures that go with a message, and the files of his that have none (Messages.swift's PictureStrip and
// SentFiles; Media.kt on Android). A picture of his own shows from the phone's copy (`onPhone`) the moment he
// sends it; any other is fetched from his computer once, off the screen's way, and kept as a file.

import { ChatFile, ChatMessage, ChatPicture } from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter, alpha } from '../core/Theme';
import { Glyph } from './Marks';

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
            .onClick(() => {
              const at = this.path(p);
              if (at !== null) {
                this.radio!.showPicture(at);
              }
            })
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

/** One picture whole, over everything: a tap anywhere closes it. */
@ComponentV2
export struct PictureWhole {
  @Param radio: Radio | null = null;

  build() {
    if (this.radio !== null && this.radio.pictureShown !== null) {
      Stack() {
        Image('file://' + this.radio.pictureShown).width('100%').height('100%').objectFit(ImageFit.Contain)
      }
      .width('100%')
      .height('100%')
      .backgroundColor(Color.Black)
      .onClick(() => this.radio!.showPicture(null))
    }
  }
}
