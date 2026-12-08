// How the app looks, as Theme.swift says it on the iPhone and Theme.kt on Android: its colours, dark first, flat;
// a fade only where something sits over the chat. Each of the three accents means one thing.
import { Rgb, colours, deskWords, feedWords, joinWords, settingsWords, composerWords, DeviceKind, DeskColours,
  DeskWords, FeedWords, JoinWords, SettingsWords, ComposerWords } from './airband_radio';

const core: DeskColours = colours();

function hex2(v: number): string {
  const n = Math.max(0, Math.min(255, Math.round(v * 255)));
  return (n < 16 ? '0' : '') + n.toString(16);
}

function rgb(c: Rgb): string {
  return '#' + hex2(c.red) + hex2(c.green) + hex2(c.blue);
}

/** A colour of the palette with some of what is behind it showing through: `a` from 0 (none of it) to 1. */
export function alpha(colour: string, a: number): string {
  return '#' + hex2(a) + colour.substring(1);
}

export class Palette {
  static readonly ground: string = '#0B0B0C';
  static readonly ink: string = '#F4F4F0';
  /** Green: someone is working; and the answer an agent itself recommends. */
  static readonly signal: string = '#3DDB96';
  /** Amber: someone is waiting on him. */
  static readonly ask: string = '#F5C452';
  static readonly card: string = '#141716';
  static readonly raised: string = '#26292A';
  static readonly field: string = '#1A1B1C';
  static readonly quiet: string = rgb(core.noTeam);
  static readonly soft: string = '#C9C9C5';
  static readonly dim: string = '#55575A';
  /** Light blue: something to read in full. */
  static readonly read: string = '#5CCCF2';
  static readonly red: string = '#FF453A';
  static readonly orange: string = '#FF9F0A';
  /** The grey of the iPhone's grouped settings sheet, and of its cards. */
  static readonly sheet: string = '#1C1C1E';
  static readonly sheetCard: string = '#2C2C2E';
  static readonly rule: string = '#3A3A3C';

  /** A colour for each team, in the order the phone hands them out (the core's, as every host draws them). */
  static team(place: number | null): string {
    if (place === null || core.teams.length == 0) {
      return Palette.quiet;
    }
    return rgb(core.teams[place % core.teams.length]);
  }
}

/**
 * The app's typeface: Inter, the nearest free font to the iPhone's system font, in the weights the screens use
 * (registered in EntryAbility, one family each). Glyphs it lacks come from the phone's own fonts.
 */
export class Inter {
  static readonly regular: string = 'Inter';
  static readonly medium: string = 'Inter Medium';
  static readonly semibold: string = 'Inter SemiBold';
  static readonly bold: string = 'Inter Bold';
}

/** The core's words for the screens, the same on every host. */
export class Words {
  static readonly scanCode: string = 'Scan code';
  static readonly desk: DeskWords = deskWords();
  static readonly feed: FeedWords = feedWords();
  static readonly join: JoinWords = joinWords(DeviceKind.Phone);
  static readonly settings: SettingsWords = settingsWords(DeviceKind.Phone);
  static readonly composer: ComposerWords = composerWords();
}
