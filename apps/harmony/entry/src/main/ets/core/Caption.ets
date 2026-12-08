// What the voice is saying now, as the core hands it over (`DeskHost.words`): the words, where each starts in them
// and when each is said. The native library plays the sound and keeps no clock of it the app can read, so the clip
// is timed from when its words came: the core hands them over just before the first of its sound.
import { DeskCaption, captionShown } from './airband_radio';

export class Caption {
  text: string;
  starts: Array<number>;
  atMs: Array<number>;
  /** When the clip began to sound, as the phone's clock says (milliseconds since 1970). */
  began: number;

  constructor(text: string, starts: Array<number>, atMs: Array<number>) {
    this.text = text;
    this.starts = starts;
    this.atMs = atMs;
    this.began = Date.now();
  }

  /** More timings of the same clip. */
  more(starts: Array<number>, atMs: Array<number>): void {
    this.starts = this.starts.concat(starts);
    this.atMs = this.atMs.concat(atMs);
  }

  /** The part in view now, split at the end of the word being said: the core's. */
  shown(): DeskCaption {
    return captionShown(this.text, this.starts, this.atMs, Math.max(0, Date.now() - this.began));
  }
}
