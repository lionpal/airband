// What he attaches (Attach.swift, AttachPrepare.swift; Attach.kt on Android): picked with the system's own
// pickers, put in the tray at once, then made ready to send off the screen's way. The core takes each from the
// moment he picks it (`attachLater`), sends it with his next words even while it is still being made ready, and
// says how far it has got (`view.uploads`). A photo is made no larger than the core's rules say, turned the way it
// was taken, and kept as JPEG; a video is made the size the rules say, with its first frame as its picture; any
// other file is copied as it is.

import { fileIo } from '@kit.CoreFileKit';
import { image } from '@kit.ImageKit';
import { media } from '@kit.MediaKit';
import { photoAccessHelper } from '@kit.MediaLibraryKit';
import { picker } from '@kit.CoreFileKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { Radio } from './Radio';
import {
  AttachKind, AttachRules, ChatMessage, DeskLook, NoteLevel, RadioException, VideoSize, attachName, attachRefusal,
  attachRules, errorWords
} from './airband_radio';
import { Words } from './Theme';

/** One thing in the tray: the desk's id for it, its name and size, its small picture once there is one. */
@ObservedV2
export class TrayItem {
  id: string;
  name: string;
  bytes: number;
  photo: boolean;
  video: boolean;
  /** What it is called when sent: the first thing he attached is 1, and so on. */
  number: number;
  @Trace thumb: image.PixelMap | null = null;
  @Trace why: string | null = null;
  /** For a photo: the file made ready to send, to see whole and draw on. Nothing until it is made. */
  @Trace made: string | null = null;

  constructor(id: string, name: string, bytes: number, photo: boolean, video: boolean, number: number) {
    this.id = id;
    this.name = name;
    this.bytes = bytes;
    this.photo = photo;
    this.video = video;
    this.number = number;
  }
}

/**
 * What is shown whole over everything: one of a message's pictures (`m`, from `start`), or a photo in the tray
 * (`item`), opened to draw on.
 */
export class Viewing {
  m: ChatMessage | null;
  start: string;
  item: TrayItem | null;

  constructor(m: ChatMessage | null, start: string, item: TrayItem | null) {
    this.m = m;
    this.start = start;
    this.item = item;
  }
}

let rulesNow: AttachRules | null = null;

export function rules(): AttachRules {
  if (rulesNow === null) {
    rulesNow = attachRules();
  }
  return rulesNow;
}

/** Where what he attached is made ready, and kept while the desk holds it. */
export function attachDir(radio: Radio, id: string): string {
  return radio.abilityContext().cacheDir + '/attach/' + id;
}

/** What the system's picker offers: the kinds the core says he can attach. */
function pickable(): photoAccessHelper.PhotoViewMIMETypes {
  const kinds = rules().kinds;
  if (kinds.includes(AttachKind.Video)) {
    return kinds.includes(AttachKind.Photo) ? photoAccessHelper.PhotoViewMIMETypes.IMAGE_VIDEO_TYPE :
      photoAccessHelper.PhotoViewMIMETypes.VIDEO_TYPE;
  }
  return photoAccessHelper.PhotoViewMIMETypes.IMAGE_TYPE;
}

export function pickableTypes(): photoAccessHelper.PhotoViewMIMETypes {
  return pickable();
}

/** His photos and videos, from the system's picker: as many at once as the rules let. */
export async function pickPhotos(radio: Radio): Promise<boolean> {
  const options = new photoAccessHelper.PhotoSelectOptions();
  options.MIMEType = pickable();
  options.maxSelectNumber = Math.max(1, rules().mostAtOnce);
  const got = await new photoAccessHelper.PhotoViewPicker().select(options);
  if (got.photoUris.length == 0) {
    return false;
  }
  attachMedia(radio, got.photoUris);
  return true;
}

/** Any file, from the system's file picker. A photo or a video goes the way one from his photos does. */
export async function pickFiles(radio: Radio): Promise<boolean> {
  const options = new picker.DocumentSelectOptions();
  options.maxSelectNumber = Math.max(1, rules().mostAtOnce);
  const uris = await new picker.DocumentViewPicker(radio.abilityContext()).select(options);
  if (uris.length == 0) {
    return false;
  }
  for (const uri of uris.slice(0, Math.max(1, rules().mostAtOnce))) {
    add(radio, uri, kindOf(nameOf(uri)), null, true);
  }
  return true;
}

/** Photos and videos from his library (the picker, the row of recent ones, the camera): each in the tray at once. */
export function attachMedia(radio: Radio, uris: string[]): void {
  for (const uri of uris) {
    const kind = kindOf(nameOf(uri));
    add(radio, uri, kind === null ? AttachKind.Photo : kind, null, false);
  }
}

/**
 * A picture in the chat, as it is: in the tray as a new photo, for his next message, made ready as one from his
 * photos is. `re`: the message it is from, whose computer it goes to unless the tray holds something for another.
 */
export function attachPicture(radio: Radio, path: string, re: string | null): void {
  add(radio, path, AttachKind.Photo, re, false);
}

/** The same, as he drew on it: the picture with his lines, as JPEG. */
export function attachDrawn(radio: Radio, jpeg: ArrayBuffer, re: string | null): void {
  const item = newItem(radio, 'drawn.jpg', jpeg.byteLength, AttachKind.Photo, re);
  if (item === null) {
    return;
  }
  const dir = attachDir(radio, item.id);
  try {
    fileIo.mkdirSync(dir, true);
    write(dir + '/drawn.jpg', jpeg);
  } catch (e) {
    unmade(radio, item, Words.composer.unread);
    return;
  }
  make(radio, dir + '/drawn.jpg', item).then(() => radio.refresh());
}

/**
 * He drew on a photo in the tray: the picture with his lines takes its place. The new one is given its id before
 * the old one is let go of, so the tray never loses a picture: when the desk will not take the new one, the old
 * one stays as it was.
 */
export function markUp(radio: Radio, item: TrayItem, jpeg: ArrayBuffer): void {
  const at = radio.tray.findIndex(t => t.id == item.id);
  if (at < 0) {
    return;
  }
  const v = radio.view;
  let id: string;
  try {
    id = radio.desk.attachLater(null, v === null ? null : v.focus.room, v === null ? null : v.focus.agent);
  } catch (e) {
    radio.tell(e instanceof RadioException ? errorWords((e as RadioException).error) : notDrawn, NoteLevel.Error);
    return;
  }
  const next = new TrayItem(id, item.name, jpeg.byteLength, true, false, item.number);
  const dir = attachDir(radio, id);
  try {
    fileIo.mkdirSync(dir, true);
    write(dir + '/drawn.jpg', jpeg);
  } catch (e) {
    try {
      radio.desk.detach(id);
    } catch (e2) {
      // gone already
    }
    radio.tell(notDrawn, NoteLevel.Error);
    return;
  }
  try {
    radio.desk.detach(item.id);
  } catch (e) {
    // gone already
  }
  removeDir(attachDir(radio, item.id));
  next.thumb = item.thumb;
  const tray = radio.tray.slice();
  tray[at] = next;
  radio.tray = tray;
  radio.refresh();
  make(radio, dir + '/drawn.jpg', next).then(() => radio.refresh());
}

export const notDrawn: string = 'The drawing could not be added.';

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

/** What kind of thing a file is, by its name's ending: a photo or a video the core makes ready, else nothing. */
function kindOf(name: string): AttachKind | null {
  const dot = name.lastIndexOf('.');
  const ending = dot < 0 ? '' : name.substring(dot + 1).toLowerCase();
  const kinds = rules().kinds;
  if (['jpg', 'jpeg', 'png', 'heic', 'heif', 'webp', 'bmp'].includes(ending) && kinds.includes(AttachKind.Photo)) {
    return AttachKind.Photo;
  }
  if (['mp4', 'mov', 'm4v', '3gp', 'mkv', 'webm'].includes(ending) && kinds.includes(AttachKind.Video)) {
    return AttachKind.Video;
  }
  return null;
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

/** The number the next thing he attaches is called by: one past the highest in the tray. */
function nextNumber(radio: Radio): number {
  let most = 0;
  for (const t of radio.tray) {
    most = Math.max(most, t.number);
  }
  return most + 1;
}

/** A new item in the tray, shown at once while it is made ready; nothing when the desk would not take it. */
function newItem(radio: Radio, name: string, bytes: number, kind: AttachKind | null, re: string | null): TrayItem | null {
  const v = radio.view;
  let id: string;
  try {
    id = radio.desk.attachLater(re, v === null ? null : v.focus.room, v === null ? null : v.focus.agent);
  } catch (e) {
    radio.tell(e instanceof RadioException ? errorWords((e as RadioException).error) : 'It couldn’t be attached.', NoteLevel.Error);
    return null;
  }
  const item = new TrayItem(id, name, bytes, kind == AttachKind.Photo, kind == AttachKind.Video, nextNumber(radio));
  radio.tray.push(item);
  radio.refresh();
  return item;
}

/**
 * Put one in the tray at once, then make it ready and hand it to the desk. `kind`: a photo or a video, made ready
 * as one; nothing for a file sent as it is. `fromFiles`: picked in Files, where a photo or video the phone cannot
 * make ready is sent as it is instead.
 */
function add(radio: Radio, uri: string, kind: AttachKind | null, re: string | null, fromFiles: boolean): void {
  const bytes = sizeOf(uri);
  // a file larger than his computer takes: refused before any of it is copied. A photo or video from his library
  // is judged once it is made smaller (the desk keeps to the same rule)
  const refused = fromFiles || kind === null ? attachRefusal(Math.max(0, bytes)) : null;
  if (refused !== null) {
    radio.tell(refused, NoteLevel.Error);
    return;
  }
  const item = newItem(radio, nameOf(uri), bytes, kind, re);
  if (item === null) {
    return;
  }
  make(radio, uri, item).then(() => {
    // a photo or video from Files that the phone could not make ready: sent as it is
    if (item.why !== null && fromFiles && kind !== null && radio.tray.some(t => t.id == item.id)) {
      sendAsIs(radio, uri, item);
    }
    radio.refresh();
  });
}

/** Make one ready: a photo shrunk, a video made smaller, any other file copied. Why not, in the tray and to the desk. */
async function make(radio: Radio, uri: string, item: TrayItem): Promise<void> {
  const dir = attachDir(radio, item.id);
  try {
    fileIo.mkdirSync(dir, true);
    if (item.photo) {
      const made = await shrink(uri, dir, attachName(AttachKind.Photo, item.number));
      item.thumb = made.thumb;
      item.made = made.path;
      radio.desk.attachMade(item.id, made.path, made.name, made.look);
    } else if (item.video) {
      const made = await smaller(uri, dir, attachName(AttachKind.Video, item.number));
      item.thumb = made.thumb;
      radio.desk.attachMade(item.id, made.path, made.name, made.look);
    } else {
      copyAsIs(uri, dir, item);
    }
  } catch (e) {
    const why = e instanceof RadioException ? errorWords((e as RadioException).error) :
      (e instanceof NotSmaller ? Words.composer.notSmaller : Words.composer.unread);
    unmade(radio, item, why);
  }
}

function copyAsIs(uri: string, dir: string, item: TrayItem): void {
  const path = dir + '/' + item.name;
  const from = fileIo.openSync(uri, fileIo.OpenMode.READ_ONLY);
  const to = fileIo.openSync(path, fileIo.OpenMode.CREATE | fileIo.OpenMode.WRITE_ONLY | fileIo.OpenMode.TRUNC);
  try {
    fileIo.copyFileSync(from.fd, to.fd);
  } finally {
    fileIo.closeSync(from);
    fileIo.closeSync(to);
  }
}

/** A photo or video the phone could not make ready, from Files: sent as it is, under its own name, as a file. */
function sendAsIs(radio: Radio, uri: string, item: TrayItem): void {
  const v = radio.view;
  let id: string;
  try {
    id = radio.desk.attachLater(null, v === null ? null : v.focus.room, v === null ? null : v.focus.agent);
  } catch (e) {
    return;
  }
  const next = new TrayItem(id, item.name, item.bytes, false, false, item.number);
  const dir = attachDir(radio, id);
  try {
    fileIo.mkdirSync(dir, true);
    copyAsIs(uri, dir, next);
    radio.desk.attachMade(id, dir + '/' + next.name, next.name, null);
  } catch (e) {
    try {
      radio.desk.detach(id);
    } catch (e2) {
      // gone already
    }
    removeDir(dir);
    return;
  }
  try {
    radio.desk.detach(item.id);
  } catch (e) {
    // gone already
  }
  removeDir(attachDir(radio, item.id));
  radio.tray = radio.tray.map(t => t.id == item.id ? next : t);
}

function unmade(radio: Radio, item: TrayItem, why: string): void {
  try {
    radio.desk.attachUnmade(item.id, why);
  } catch (e2) {
    // the desk let go of it already
  }
  item.why = why;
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

/**
 * The picture in this file (a path or a uri), no larger than `long` on its long side, turned the way it was
 * taken. `editable`: to be drawn on.
 */
export async function readPicture(uri: string, long: number, editable: boolean): Promise<image.PixelMap> {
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
    const scale = Math.min(1, long / Math.max(info.size.width, info.size.height));
    const width = Math.max(1, Math.round(info.size.width * scale));
    const height = Math.max(1, Math.round(info.size.height * scale));
    const pixels = await source.createPixelMap({ desiredSize: { width: width, height: height }, editable: editable });
    if (turn != 0) {
      await pixels.rotate(turn);
    }
    return pixels;
  } finally {
    await source.release();
    fileIo.closeSync(file);
  }
}

/** A photo made no larger than the rules say on its long side, turned the way it was taken, as JPEG. */
async function shrink(uri: string, dir: string, name: string): Promise<Made> {
  const pixels = await readPicture(uri, rules().photoLongSide, false);
  const shown = await pixels.getImageInfo();
  const jpeg = await jpegOf(pixels, rules().photoQuality);
  const path = dir + '/' + name;
  write(path, jpeg);
  // the chat's picture of it: the photo itself, kept beside it
  const still = dir + '/still.jpg';
  write(still, jpeg);
  return { path: path, name: name, look: new DeskLook(still, shown.size.width, shown.size.height, null, false), thumb: pixels };
}

/** A picture as JPEG, at `quality` from 0 to 1. */
export async function jpegOf(pixels: image.PixelMap, quality: number): Promise<ArrayBuffer> {
  const packer = image.createImagePacker();
  try {
    return await packer.packing(pixels, { format: 'image/jpeg', quality: Math.min(100, Math.max(1, Math.round(quality * 100))) });
  } finally {
    await packer.release();
  }
}

/** A video that could not be made smaller: it is not sent, and the whole recording never goes in its place. */
class NotSmaller extends Error {
}

/** The largest a video is made, long side by short side, for the size the core says. */
function videoBox(size: VideoSize): number[] {
  if (size == VideoSize.Qhd960x540) {
    return [960, 540];
  }
  return [960, 540];
}

/** An even number of pixels, as a video's encoder needs. */
function even(n: number): number {
  return Math.max(2, Math.round(n / 2) * 2);
}

/**
 * A video made the size the core says, with its first frame as its picture and how long it is. The system's
 * transcoder makes it; one it cannot make is not sent (`NotSmaller`).
 */
async function smaller(uri: string, dir: string, name: string): Promise<Made> {
  // how long it is, and how large as recorded
  const metaFile = fileIo.openSync(uri, fileIo.OpenMode.READ_ONLY);
  let seconds = 0;
  let width = 0;
  let height = 0;
  let turn = 0;
  try {
    const meta = await media.createAVMetadataExtractor();
    meta.fdSrc = { fd: metaFile.fd };
    const info = await meta.fetchMetadata();
    await meta.release();
    seconds = Number(info.duration ?? '0') / 1000;
    width = Number(info.videoWidth ?? '0');
    height = Number(info.videoHeight ?? '0');
    turn = Number(info.videoOrientation ?? '0');
  } finally {
    fileIo.closeSync(metaFile);
  }
  // its first frame, turned the way it is seen, no larger than the rules' frame
  const frameFile = fileIo.openSync(uri, fileIo.OpenMode.READ_ONLY);
  let frame: image.PixelMap;
  try {
    const frames = await media.createAVImageGenerator();
    frames.fdSrc = { fd: frameFile.fd };
    frame = await frames.fetchFrameByTime(0, media.AVImageQueryOptions.AV_IMAGE_QUERY_CLOSEST_SYNC, {});
    await frames.release();
  } finally {
    fileIo.closeSync(frameFile);
  }
  let got = (await frame.getImageInfo()).size;
  // a frame handed over as recorded, of a video to be seen turned: turned here
  if ((turn == 90 || turn == 270) && width > 0 && height > 0 && (got.width > got.height) == (width > height)) {
    await frame.rotate(turn);
    got = (await frame.getImageInfo()).size;
  }
  const side = rules().frameSide;
  const k = Math.min(1, side / Math.max(got.width, got.height, 1));
  if (k < 1) {
    await frame.scale(k, k);
    got = (await frame.getImageInfo()).size;
  }
  const still = dir + '/still.jpg';
  write(still, await jpegOf(frame, rules().photoQuality));

  // the video itself, made smaller
  const path = dir + '/' + name;
  const box = videoBox(rules().videoSize);
  const long = Math.max(width, height);
  const short = Math.min(width, height);
  const fit = long > 0 && short > 0 ? Math.min(1, box[0] / long, box[1] / short) : 1;
  const config: media.AVTranscoderConfig = {
    fileFormat: media.ContainerFormatType.CFT_MPEG_4,
    audioCodec: media.CodecMimeType.AUDIO_AAC,
    videoCodec: media.CodecMimeType.VIDEO_AVC,
    // about what the iPhone's 960 by 540 export makes: a minute of it is a few tens of megabytes
    videoBitrate: 2500000,
    audioBitrate: 128000
  };
  if (fit < 1) {
    config.videoFrameWidth = even(width * fit);
    config.videoFrameHeight = even(height * fit);
  }
  const from = fileIo.openSync(uri, fileIo.OpenMode.READ_ONLY);
  const to = fileIo.openSync(path, fileIo.OpenMode.CREATE | fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.TRUNC);
  try {
    const maker = await media.createAVTranscoder();
    const finished = new Promise<void>((done, failed) => {
      maker.on('complete', () => done());
      maker.on('error', (e: BusinessError) => failed(new NotSmaller(e.message)));
    });
    maker.fdSrc = { fd: from.fd };
    maker.fdDst = to.fd;
    try {
      await maker.prepare(config);
      await maker.start();
      await finished;
    } catch (e) {
      throw e instanceof NotSmaller ? e : new NotSmaller(String(e));
    } finally {
      await maker.release();
    }
  } finally {
    fileIo.closeSync(from);
    fileIo.closeSync(to);
  }
  return {
    path: path,
    name: name,
    look: new DeskLook(still, got.width, got.height, seconds > 0 ? seconds : null, true),
    thumb: frame
  };
}

function write(path: string, bytes: ArrayBuffer): void {
  const f = fileIo.openSync(path, fileIo.OpenMode.CREATE | fileIo.OpenMode.WRITE_ONLY | fileIo.OpenMode.TRUNC);
  try {
    fileIo.writeSync(f.fd, bytes);
  } finally {
    fileIo.closeSync(f);
  }
}

function removeDir(dir: string): void {
  try {
    fileIo.rmdirSync(dir);
  } catch (e) {
    // nothing was made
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
  removeDir(attachDir(radio, item.id));
  radio.refresh();
}
