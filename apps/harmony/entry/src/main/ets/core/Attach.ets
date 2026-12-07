// What he attaches (Attach.swift, AttachPrepare.swift; Attach.kt on Android): picked with the system's own
// pickers, put in the tray at once, then made ready to send off the screen's way. The core takes each from the
// moment he picks it (`attachLater`), sends it with his next words even while it is still being made ready, and
// says how far it has got (`view.uploads`). A photo is made no larger than the core's rules say, turned the way it
// was taken, and kept as JPEG; any other file is copied as it is.

import { fileIo } from '@kit.CoreFileKit';
import { image } from '@kit.ImageKit';
import { photoAccessHelper } from '@kit.MediaLibraryKit';
import { picker } from '@kit.CoreFileKit';
import { Radio } from './Radio';
import { AttachRules, DeskLook, NoteLevel, RadioException, attachRefusal, attachRules, errorWords } from './airband_radio';

/** One thing in the tray: the desk's id for it, its name and size, its small picture once there is one. */
@ObservedV2
export class TrayItem {
  id: string;
  name: string;
  bytes: number;
  photo: boolean;
  @Trace thumb: image.PixelMap | null = null;
  @Trace why: string | null = null;

  constructor(id: string, name: string, bytes: number, photo: boolean) {
    this.id = id;
    this.name = name;
    this.bytes = bytes;
    this.photo = photo;
  }
}

let rulesNow: AttachRules | null = null;

function rules(): AttachRules {
  if (rulesNow === null) {
    rulesNow = attachRules();
  }
  return rulesNow;
}

/** Where what he attached is made ready, and kept while the desk holds it. */
export function attachDir(radio: Radio, id: string): string {
  return radio.abilityContext().cacheDir + '/attach/' + id;
}

/** His photos, from the system's picker: as many at once as the rules let. */
export async function pickPhotos(radio: Radio): Promise<boolean> {
  const options = new photoAccessHelper.PhotoSelectOptions();
  options.MIMEType = photoAccessHelper.PhotoViewMIMETypes.IMAGE_TYPE;
  options.maxSelectNumber = Math.max(2, rules().mostAtOnce);
  const got = await new photoAccessHelper.PhotoViewPicker().select(options);
  if (got.photoUris.length == 0) {
    return false;
  }
  add(radio, got.photoUris, true);
  return true;
}

/** Any file, from the system's file picker. */
export async function pickFiles(radio: Radio): Promise<boolean> {
  const options = new picker.DocumentSelectOptions();
  options.maxSelectNumber = Math.max(2, rules().mostAtOnce);
  const uris = await new picker.DocumentViewPicker(radio.abilityContext()).select(options);
  if (uris.length == 0) {
    return false;
  }
  add(radio, uris, false);
  return true;
}

/** A picked file's name, from its uri. */
function nameOf(uri: string): string {
  const last = uri.substring(uri.lastIndexOf('/') + 1);
  let name = last;
  try {
    name = decodeURIComponent(last);
  } catch (e) {
    name = last;
  }
  name = name.replace(/[\/\\]/g, '_').trim();
  return name.length > 0 ? name : 'file';
}

function sizeOf(uri: string): number {
  try {
    const f = fileIo.openSync(uri, fileIo.OpenMode.READ_ONLY);
    const size = fileIo.statSync(f.fd).size;
    fileIo.closeSync(f);
    return size;
  } catch (e) {
    return -1;
  }
}

/** Put what he picked in the tray at once, then make each ready and hand it to the desk. */
function add(radio: Radio, uris: string[], photos: boolean): void {
  const v = radio.view;
  for (const uri of uris) {
    const name = nameOf(uri);
    const bytes = sizeOf(uri);
    // larger than his computer takes: refused before any of it is copied
    const refused = attachRefusal(Math.max(0, bytes));
    if (refused !== null) {
      radio.tell(refused, NoteLevel.Error);
      continue;
    }
    let id: string;
    try {
      id = radio.desk.attachLater(null, v === null ? null : v.focus.room, v === null ? null : v.focus.agent);
    } catch (e) {
      radio.tell(e instanceof RadioException ? errorWords((e as RadioException).error) : 'It couldn’t be attached.', NoteLevel.Error);
      return;
    }
    const item = new TrayItem(id, name, bytes, photos);
    radio.tray.push(item);
    radio.refresh();
    make(radio, uri, item).then(() => radio.refresh());
  }
}

/** Make one ready: a photo shrunk, any other file copied. Why not, in the tray and to the desk. */
async function make(radio: Radio, uri: string, item: TrayItem): Promise<void> {
  const dir = attachDir(radio, item.id);
  try {
    fileIo.mkdirSync(dir, true);
    if (item.photo) {
      const made = await shrink(uri, dir, item.name);
      item.thumb = made.thumb;
      radio.desk.attachMade(item.id, made.path, made.name, made.look);
    } else {
      const path = dir + '/' + item.name;
      const from = fileIo.openSync(uri, fileIo.OpenMode.READ_ONLY);
      const to = fileIo.openSync(path, fileIo.OpenMode.CREATE | fileIo.OpenMode.WRITE_ONLY | fileIo.OpenMode.TRUNC);
      try {
        fileIo.copyFileSync(from.fd, to.fd);
      } finally {
        fileIo.closeSync(from);
        fileIo.closeSync(to);
      }
      radio.desk.attachMade(item.id, path, item.name, null);
    }
  } catch (e) {
    const why = e instanceof RadioException ? errorWords((e as RadioException).error) : 'It couldn’t be read on this phone.';
    try {
      radio.desk.attachUnmade(item.id, why);
    } catch (e2) {
      // the desk let go of it already
    }
    item.why = why;
  }
}

/** How far a photo was turned as it was taken, from its EXIF orientation. */
function turnOf(orientation: string): number {
  const o = orientation.toLowerCase();
  if (o.startsWith('right-top') || o.includes('90')) {
    return 90;
  }
  if (o.startsWith('bottom-right') || o.includes('180')) {
    return 180;
  }
  if (o.startsWith('left-bottom') || o.includes('270')) {
    return 270;
  }
  return 0;
}

interface Made {
  path: string;
  name: string;
  look: DeskLook;
  thumb: image.PixelMap;
}

/** A photo made no larger than the rules say on its long side, turned the way it was taken, as JPEG. */
async function shrink(uri: string, dir: string, picked: string): Promise<Made> {
  const file = fileIo.openSync(uri, fileIo.OpenMode.READ_ONLY);
  const source = image.createImageSource(file.fd);
  try {
    const info = await source.getImageInfo();
    let turn = 0;
    try {
      turn = turnOf(await source.getImageProperty(image.PropertyKey.ORIENTATION));
    } catch (e) {
      turn = 0;
    }
    const long = rules().photoLongSide;
    const scale = Math.min(1, long / Math.max(info.size.width, info.size.height));
    const width = Math.max(1, Math.round(info.size.width * scale));
    const height = Math.max(1, Math.round(info.size.height * scale));
    const pixels = await source.createPixelMap({ desiredSize: { width: width, height: height } });
    if (turn != 0) {
      await pixels.rotate(turn);
    }
    const shown = await pixels.getImageInfo();
    const packer = image.createImagePacker();
    const quality = Math.min(100, Math.max(1, Math.round(rules().photoQuality * 100)));
    const jpeg = await packer.packing(pixels, { format: 'image/jpeg', quality: quality });
    await packer.release();
    const dot = picked.lastIndexOf('.');
    const name = (dot > 0 ? picked.substring(0, dot) : (picked.length > 0 ? picked : 'photo')) + '.jpg';
    const path = dir + '/' + name;
    write(path, jpeg);
    // the chat's picture of it: the photo itself, kept beside it
    const still = dir + '/still.jpg';
    write(still, jpeg);
    return { path: path, name: name, look: new DeskLook(still, shown.size.width, shown.size.height, null, false), thumb: pixels };
  } finally {
    await source.release();
    fileIo.closeSync(file);
  }
}

function write(path: string, bytes: ArrayBuffer): void {
  const f = fileIo.openSync(path, fileIo.OpenMode.CREATE | fileIo.OpenMode.WRITE_ONLY | fileIo.OpenMode.TRUNC);
  try {
    fileIo.writeSync(f.fd, bytes);
  } finally {
    fileIo.closeSync(f);
  }
}

/** Take one off again before it is sent. */
export function removeFromTray(radio: Radio, item: TrayItem): void {
  try {
    radio.desk.detach(item.id);
  } catch (e) {
    // gone already
  }
  radio.tray = radio.tray.filter(t => t.id != item.id);
  try {
    fileIo.rmdirSync(attachDir(radio, item.id));
  } catch (e) {
    // nothing was made
  }
  radio.refresh();
}
