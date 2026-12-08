// How each of his computers is drawn, as he chose it (RadioModel+Computers.swift `glyph`, PicturePicker.swift). The
// iPhone's own drawings are the same here (media/picture_*, from its asset catalogue, as Android has them); where
// the iPhone uses a system symbol, Material's nearest one stands in, as on Android.
import { ComputerPicture, DeskComputer, DeskView, PictureChoice, computerPictures } from '../core/airband_radio';
import { Palette, Inter } from '../core/Theme';
import { Glyph } from './Marks';

/** The mark for a picture. */
export function pictureMark(p: ComputerPicture): Resource {
  switch (p) {
    case ComputerPicture.Laptop:
      return $r('app.media.ic_laptop');
    case ComputerPicture.Mini:
      return $r('app.media.ic_router');
    case ComputerPicture.Studio:
      return $r('app.media.ic_inventory_2');
    case ComputerPicture.Imac:
      return $r('app.media.ic_desktop_mac');
    case ComputerPicture.Pro:
      return $r('app.media.ic_phone_android');
    case ComputerPicture.Pc:
      return $r('app.media.ic_computer');
    case ComputerPicture.Server:
      return $r('app.media.ic_dns');
    case ComputerPicture.Chip:
      return $r('app.media.ic_memory');
    case ComputerPicture.Tower:
      return $r('app.media.picture_computer_tower');
    case ComputerPicture.Cat:
      return $r('app.media.picture_face_cat');
    case ComputerPicture.Alien:
      return $r('app.media.picture_face_alien');
    case ComputerPicture.Paw:
      return $r('app.media.ic_pets');
    case ComputerPicture.Game:
      return $r('app.media.ic_sports_esports');
    case ComputerPicture.Flame:
      return $r('app.media.ic_local_fire_department');
    case ComputerPicture.Bolt:
      return $r('app.media.ic_bolt');
    case ComputerPicture.Star:
      return $r('app.media.ic_star_outline');
    case ComputerPicture.Leaf:
      return $r('app.media.ic_eco');
    case ComputerPicture.Dog:
      return $r('app.media.ic_pets');
    case ComputerPicture.Fox:
      return $r('app.media.picture_face_fox');
    case ComputerPicture.Rabbit:
      return $r('app.media.ic_cruelty_free');
    case ComputerPicture.Panda:
      return $r('app.media.picture_face_panda');
    case ComputerPicture.Owl:
      return $r('app.media.picture_face_owl');
    case ComputerPicture.Frog:
      return $r('app.media.picture_face_frog');
    case ComputerPicture.Fish:
      return $r('app.media.ic_set_meal');
    case ComputerPicture.Octopus:
      return $r('app.media.picture_octopus');
    case ComputerPicture.Ghost:
      return $r('app.media.picture_face_ghost');
    case ComputerPicture.Robot:
      return $r('app.media.picture_face_robot');
    case ComputerPicture.Skull:
      return $r('app.media.picture_face_skull');
    case ComputerPicture.Smiley:
      return $r('app.media.picture_face_smiley');
    case ComputerPicture.Rocket:
      return $r('app.media.picture_rocket');
    case ComputerPicture.Ufo:
      return $r('app.media.picture_ufo');
    case ComputerPicture.Planet:
      return $r('app.media.picture_planet');
    case ComputerPicture.Moon:
      return $r('app.media.ic_bedtime');
    case ComputerPicture.Sun:
      return $r('app.media.ic_wb_sunny');
    case ComputerPicture.Cloud:
      return $r('app.media.ic_cloud');
    case ComputerPicture.Rainbow:
      return $r('app.media.ic_looks');
    case ComputerPicture.Tree:
      return $r('app.media.ic_park');
    case ComputerPicture.Flower:
      return $r('app.media.picture_flower');
    case ComputerPicture.Mushroom:
      return $r('app.media.picture_mushroom');
    case ComputerPicture.Cactus:
      return $r('app.media.picture_cactus');
    case ComputerPicture.Pizza:
      return $r('app.media.picture_pizza');
    case ComputerPicture.Coffee:
      return $r('app.media.ic_coffee');
    case ComputerPicture.Donut:
      return $r('app.media.picture_donut');
    case ComputerPicture.Crown:
      return $r('app.media.ic_emoji_events');
    case ComputerPicture.Gem:
      return $r('app.media.picture_gem');
    case ComputerPicture.Heart:
      return $r('app.media.ic_favorite_border');
    case ComputerPicture.Music:
      return $r('app.media.ic_music_note');
    case ComputerPicture.Headphones:
      return $r('app.media.ic_headphones');
    case ComputerPicture.Dice:
      return $r('app.media.ic_casino');
    case ComputerPicture.Anchor:
      return $r('app.media.picture_anchor');
    default:
      return $r('app.media.ic_monitor');
  }
}

/** The picture a computer is drawn with, by its id; a plain computer for one not known. */
export function pictureOf(v: DeskView | null, computer: string): ComputerPicture {
  if (v === null) {
    return ComputerPicture.Plain;
  }
  const c = v.stations.find((s: DeskComputer) => s.id == computer);
  return c === undefined ? ComputerPicture.Plain : c.picture;
}

/** A computer's mark, by its id. */
export function computerMark(v: DeskView | null, computer: string): Resource {
  return pictureMark(pictureOf(v, computer));
}

const CELL: number = 44;
const GAP: number = 6;
const PER_ROW: number = 6;
const PAD: number = 14;

/**
 * A computer's row in Settings: its name, and the picture it is drawn with, which opens a grid to pick another:
 * computers, then the fun ones, as the core lists them; the one it has ringed.
 */
@ComponentV2
export struct PictureRow {
  @Param computer: DeskComputer | null = null;
  @Event picked: (p: ComputerPicture) => void = (p: ComputerPicture) => {};
  @Local open: boolean = false;

  @Builder
  grid() {
    Scroll() {
      Grid() {
        ForEach(computerPictures(), (p: PictureChoice) => {
          GridItem() {
            Stack() {
              Glyph(pictureMark(p.picture), 22, Palette.ink)
            }
            .width(CELL)
            .height(CELL)
            .borderRadius(CELL / 2)
            .border(this.computer !== null && p.picture == this.computer.picture ?
              { width: 2, color: Palette.signal, radius: CELL / 2 } : { width: 0 })
            .accessibilityText(p.name)
            .onClick(() => {
              this.picked(p.picture);
              this.open = false;
            })
          }
        }, (p: PictureChoice) => p.picture.toString())
      }
      .columnsTemplate('1fr '.repeat(PER_ROW).trim())
      .columnsGap(GAP)
      .rowsGap(GAP)
      .width(CELL * PER_ROW + GAP * (PER_ROW - 1))
      .height(Math.ceil(computerPictures().length / PER_ROW) * (CELL + GAP) - GAP)
    }
    .padding(PAD)
    .scrollBar(BarState.Off)
    .width(CELL * PER_ROW + GAP * (PER_ROW - 1) + PAD * 2)
    .constraintSize({ maxHeight: 470 })
  }

  build() {
    if (this.computer !== null) {
      Row({ space: 8 }) {
        Text(this.computer.name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis }).layoutWeight(1)
        Glyph(pictureMark(this.computer.picture), 17, Palette.soft)
        Column() {
          Glyph($r('app.media.ic_expand_less'), 12, Palette.dim)
          Stack() {
            Glyph($r('app.media.ic_expand_more'), 12, Palette.dim)
          }
          .margin({ top: -5 })
        }
      }
      .layoutWeight(1)
      .constraintSize({ minHeight: 56 })
      .accessibilityText(this.computer.name)
      .onClick(() => {
        this.open = true;
      })
      .bindPopup(this.open, {
        builder: this.grid,
        placement: Placement.Bottom,
        popupColor: Palette.sheetCard,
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
