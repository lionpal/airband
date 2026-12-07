// When the hints show (Hints.swift): each says one thing, where it helps, and goes for good once he has used what
// it is about. What they say is the core's (`voiceWords`); when, and how often, is kept on the phone.
import { preferences } from '@kit.ArkData';
import { Radio } from './Radio';

/** How many turns at the microphone he has spoken in with the hint up: after a few he knows it. */
const MIC_TURNS = 'hint.micTurns';
const MIC_TURNS_ENOUGH = 3;
/** When he last had the speaker on, and when the hint for it was last shown (seconds since 1970; 0 for never). */
const SPEAKER_USED = 'speaker.used';
const SPEAKER_HINTED = 'speaker.hinted';
/** Not used for this long counts as not used. */
const SPEAKER_FORGOTTEN = 30 * 24 * 3600;

function store(): preferences.Preferences {
  return preferences.getPreferencesSync(Radio.get().abilityContext(), { name: 'airband' });
}

function now(): number {
  return Date.now() / 1000;
}

function keep(key: string, value: number): void {
  const p = store();
  p.putSync(key, value);
  p.flush();
}

export class Hints {
  /** When this run of the app began, in milliseconds since 1970, as messages are timed: his messages since then are
   * the ones a reply can be to. */
  static readonly since: number = Date.now();
  /** The speaker's hint has been shown this run. */
  static speakerShownNow: boolean = false;

  static micHintDue(): boolean {
    return (store().getSync(MIC_TURNS, 0) as number) < MIC_TURNS_ENOUGH;
  }

  static spokeWithMicHint(): void {
    keep(MIC_TURNS, (store().getSync(MIC_TURNS, 0) as number) + 1);
  }

  static speakerHintDue(): boolean {
    const p = store();
    const used = p.getSync(SPEAKER_USED, 0) as number;
    const hinted = p.getSync(SPEAKER_HINTED, 0) as number;
    const lately = used > 0 && now() - used < SPEAKER_FORGOTTEN;
    return !lately && hinted <= used;
  }

  static speakerHinted(): void {
    keep(SPEAKER_HINTED, now());
  }

  static speakerUsed(): void {
    keep(SPEAKER_USED, now());
  }
}
