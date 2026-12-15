// What he can choose for each job, as cards (Choices.swift): the same picker is the body of a first-run screen and
// of that job's Settings page. What can be chosen, how each stands and the words for each job are the core's.
import {
  Choice, ChoiceJob, ChoicePlace, ChoiceState, ChoiceState_CannotRun, ChoiceState_Working, ChoiceState_Failed,
  ChoiceState_NotReady, ChoiceState_NeedsDownload, ChoiceState_Stale, CodingTool, ContactNote, DeskJob, ServiceAsk,
  VoiceChoice
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Platform } from '../core/Platform';
import { Palette, Inter, Words } from '../core/Theme';
import { Glyph } from './Marks';
import { toolMark } from './RowMarks';
import { ContactRow } from './Contact';

/** On the first run a choice is noted and fetched at the end; in Settings it is asked about, then made at once. */
export enum ChoiceMode {
  Onboarding,
  Settings
}

export const TOOLS_HEADLINE: string = 'All your coding agents on one channel.';

function megabytesToFetch(c: Choice): number | null {
  if (c.state instanceof ChoiceState_NeedsDownload) {
    return (c.state as ChoiceState_NeedsDownload).megabytes;
  }
  if (c.state instanceof ChoiceState_Stale) {
    return (c.state as ChoiceState_Stale).megabytes;
  }
  return null;
}

/** The question before a switch in Settings. */
export function asks(job: ChoiceJob, name: string, megabytes: number | null): string {
  const fetch = megabytes === null ? null : 'Download ' + name + ' (' + megabytes.toString() + ' MB) and ';
  if (job == ChoiceJob.Reads) {
    return 'Have ' + name + ' write your summaries?';
  }
  if (job == ChoiceJob.Ears) {
    return fetch !== null ? fetch + 'listen with it?' : 'Listen with ' + name + ' on this phone?';
  }
  return fetch !== null ? fetch + 'speak with it?' : 'Speak with ' + name + ' on this phone?';
}

/** A coding tool's mark, drawn in ink. */
@Builder
export function ToolMark(id: string, side: number) {
  if (toolMark(id) !== null) {
    Glyph(toolMark(id)!, side, Palette.ink)
  }
}

/** A full-width button: ink when it can go, dim when it cannot. */
@ComponentV2
export struct BigButton {
  @Param text: string = '';
  @Param can: boolean = true;
  @Param tall: number = 44;
  @Param corner: number = 12;
  @Param busy: boolean = false;
  @Event tapped: () => void = () => {};

  build() {
    Row({ space: 8 }) {
      Text(this.text).fontSize(this.tall > 50 ? 18 : 16).fontFamily(Inter.semibold).fontColor(Palette.ground)
      if (this.busy) {
        LoadingProgress().width(16).height(16).color(Palette.ground)
      }
    }
    .width('100%')
    .constraintSize({ minHeight: this.tall })
    .justifyContent(FlexAlign.Center)
    .borderRadius(this.corner)
    .backgroundColor(this.can ? Palette.ink : Palette.dim)
    .onClick(() => {
      if (this.can) {
        this.tapped();
      }
    })
  }
}

/** A field as the iPhone draws it: on the field colour, rounded, with what it is for until he types. */
@ComponentV2
export struct Field {
  @Param value: string = '';
  @Param hint: string = '';
  @Param secret: boolean = false;
  @Event changed: (text: string) => void = (text: string) => {};

  build() {
    TextInput({ text: this.value, placeholder: this.hint })
      .type(this.secret ? InputType.Password : InputType.Normal)
      .fontFamily(Inter.regular)
      .fontSize(16)
      .fontColor(Palette.ink)
      .placeholderColor(Palette.quiet)
      .caretColor(Palette.signal)
      .backgroundColor(Palette.field)
      .borderRadius(10)
      .height(44)
      .width('100%')
      .onChange((text: string) => this.changed(text))
  }
}

/**
 * One thing he can choose, as a card: a tick, what it is, one line about it, and when it is the one chosen (or being
 * set up) whatever else it needs underneath.
 */
@ComponentV2
export struct ChoiceCard {
  @Param title: string = '';
  @Param subtitle: string = '';
  @Param chosen: boolean = false;
  @Param open: boolean = false;
  @Param tag: string | null = null;
  @Param licenseUrl: string | null = null;
  @Event openLicense: (url: string) => void = () => {};
  @Param mark: string | null = null;
  @Event tapped: () => void = () => {};
  @BuilderParam extra: () => void = this.nothing;

  @Builder
  nothing() {
  }

  build() {
    Column({ space: 12 }) {
      Row({ space: 16 }) {
        Row({ space: 12 }) {
          Glyph(this.chosen ? $r('app.media.ic_check_circle') : $r('app.media.ic_circle'), 24,
            this.chosen ? Palette.ink : Palette.dim)
          if (this.mark !== null) {
            ToolMark(this.mark, 24)
          }
          Column({ space: 2 }) {
            Row({ space: 6 }) {
              Text(this.title).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ink)
              if (this.tag !== null) {
                Text(this.tag).fontSize(11).fontFamily(Inter.bold).fontColor(Palette.ink)
                  .padding({ left: 6, right: 6, top: 1, bottom: 1 }).backgroundColor(Palette.raised).borderRadius(8)
              }
            }
            if (this.subtitle.length > 0) {
              Text(this.subtitle).fontSize(14).fontFamily(Inter.regular).fontColor(Palette.soft)
            }
          }
          .layoutWeight(1)
          .alignItems(HorizontalAlign.Start)
        }
        .layoutWeight(1)
        .onClick(() => this.tapped())
        if (this.licenseUrl !== null) {
          Text('License \u2197').fontSize(13).fontFamily(Inter.regular).fontColor(Palette.soft)
            .height(44).accessibilityText('Open license for ' + this.title + ' in browser')
            .onClick(() => {
              if (this.licenseUrl !== null) {
                this.openLicense(this.licenseUrl);
              }
            })
        }
      }
      .width('100%')
      if (this.chosen || this.open) {
        this.extra()
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
    .padding({ left: 14, right: 14, top: 13, bottom: 13 })
    .backgroundColor(Palette.card)
    .borderRadius(16)
    .border({ width: 2, color: this.chosen ? Palette.ink : Palette.raised, radius: 16 })
  }
}

/**
 * A few voices to choose from: a tile each, with a sample to hear first where there is one. The samples are
 * fetched from where each is published, so they play before anything is downloaded or any key is given.
 */
@ComponentV2
export struct VoiceGrid {
  @Param radio: Radio | null = null;
  @Param choices: Array<VoiceChoice> = [];
  @Param chosen: string = '';
  @Event picked: (v: VoiceChoice) => void = (v: VoiceChoice) => {};

  build() {
    Grid() {
      ForEach(this.choices, (v: VoiceChoice) => {
        GridItem() {
          Row({ space: 9 }) {
            if (v.preview.length > 0 && this.radio !== null) {
              Stack() {
                Glyph(this.radio.previewing == v.name ? $r('app.media.ic_stop_circle') : $r('app.media.ic_play_circle'), 28,
                  this.chosen == v.name ? Palette.ground : Palette.ink)
              }
              .accessibilityText((this.radio.previewing == v.name ? 'Stop ' : 'Hear ') + v.label)
              .onClick(() => this.radio!.preview(v))
            }
            Column({ space: 1 }) {
              Text(v.label).fontSize(15).fontFamily(Inter.semibold)
                .fontColor(this.chosen == v.name ? Palette.ground : Palette.ink)
              if (v.about.length > 0) {
                Text(v.about).fontSize(12).fontFamily(Inter.regular).maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
                  .fontColor(this.chosen == v.name ? Palette.ground : Palette.ink)
              }
            }
            .layoutWeight(1)
            .constraintSize({ minHeight: 30 })
            .justifyContent(FlexAlign.Center)
            .alignItems(HorizontalAlign.Start)
            .onClick(() => this.picked(v))
          }
          .width('100%')
          .padding({ left: 10, right: 10, top: 9, bottom: 9 })
          .borderRadius(12)
          .backgroundColor(this.chosen == v.name ? Palette.ink : Palette.raised)
        }
      }, (v: VoiceChoice) => v.name)
    }
    .columnsTemplate('1fr 1fr')
    .columnsGap(8)
    .rowsGap(8)
    .width('100%')
  }
}

/**
 * What a service needs before it can be used: its key unless one is kept, and anything else it is told. "Use it"
 * has the core try the key first; one that does not pass is not kept.
 */
@ComponentV2
struct ServiceEntry {
  @Param radio: Radio | null = null;
  @Param choice: Choice | null = null;
  @Event use: (key: string | null, told: Map<string, string>, done: (wrong: string | null) => void) => void =
    (key: string | null, told: Map<string, string>, done: (wrong: string | null) => void) => {};
  @Local typed: string = '';
  @Local told: Map<string, string> = new Map<string, string>();
  @Local more: boolean = false;
  @Local checking: boolean = false;
  @Local wrong: string | null = null;
  @Local replacing: boolean = false;

  kept(): boolean {
    return this.choice !== null && this.choice.hasKey && !this.replacing;
  }

  ready(): boolean {
    const c = this.choice;
    return c !== null && !this.checking && !(c.key && !this.kept() && this.typed.trim().length == 0);
  }

  asks(): Array<ServiceAsk> {
    const c = this.choice;
    return c === null ? [] : c.asks.filter((a) => c.voices.length == 0 || a.field != 'voice');
  }

  build() {
    if (this.choice !== null) {
      Column({ space: 10 }) {
        if (this.choice.voices.length > 0) {
          VoiceGrid({
            radio: this.radio,
            choices: this.choice.voices,
            chosen: this.told.get('voice') ?? this.choice.voice,
            picked: (v: VoiceChoice) => {
              const now = new Map<string, string>(this.told);
              now.set('voice', v.name);
              this.told = now;
            }
          })
        }
        if (this.choice.key) {
          if (this.kept()) {
            Row() {
              Text('Uses the key you already gave').fontSize(14).fontFamily(Inter.regular).fontColor(Palette.soft)
                .layoutWeight(1)
              Text('Change key').fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .onClick(() => {
                  this.replacing = true;
                })
            }
            .width('100%')
          } else {
            Field({
              value: this.typed, hint: this.choice.keyName, secret: true, changed: (t: string) => {
                this.typed = t;
              }
            })
          }
        }
        if (this.asks().length > 0) {
          if (this.more) {
            ForEach(this.asks(), (a: ServiceAsk) => {
              Field({
                value: this.told.get(a.field) ?? '',
                hint: a.usual.length == 0 ? a.question : a.question + ': ' + a.usual,
                changed: (t: string) => {
                  const now = new Map<string, string>(this.told);
                  now.set(a.field, t);
                  this.told = now;
                }
              })
            }, (a: ServiceAsk) => a.field)
          } else {
            Text('More settings').fontSize(14).fontFamily(Inter.medium).fontColor(Palette.quiet)
              .onClick(() => {
                this.more = true;
              })
          }
        }
        BigButton({
          text: 'Use it', can: this.ready(), busy: this.checking, tapped: () => {
            this.checking = true;
            this.wrong = null;
            const told = new Map<string, string>();
            this.told.forEach((v, k) => {
              if (v.trim().length > 0) {
                told.set(k, v);
              }
            });
            const key = this.typed.trim();
            this.use(key.length == 0 ? null : key, told, (problem: string | null) => {
              this.checking = false;
              this.wrong = problem;
              if (problem === null) {
                this.typed = '';
                this.replacing = false;
              }
            });
          }
        })
        if (this.wrong !== null) {
          Text(this.wrong).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.red)
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
    }
  }
}

/** Everything he can choose for one job, as cards: the one chosen is marked, and tapping another chooses it. */
@ComponentV2
export struct ChoicePicker {
  @Param radio: Radio | null = null;
  @Param job: ChoiceJob = ChoiceJob.Reads;
  @Param mode: ChoiceMode = ChoiceMode.Settings;
  @Local open: string | null = null;
  @Local more: boolean = false;
  @Local wrong: string | null = null;

  all(): Array<Choice> {
    const r = this.radio;
    if (r === null || r.view === null || r.view.settings === null) {
      return [];
    }
    const j = r.view.settings.jobs.find((j: DeskJob) => j.job == this.job);
    return j === undefined ? [] : j.choices;
  }

  shown(): Array<Choice> {
    return this.all().filter((c) => this.more || !c.more || c.chosen);
  }

  choose(c: Choice, key: string | null, told: Map<string, string>, done: (wrong: string | null) => void): void {
    this.wrong = null;
    const r = this.radio!;
    r.work(r.desk.chooseForAsync(this.job, c.id, key, told, this.mode == ChoiceMode.Onboarding), (problem) => {
      if (problem === null) {
        this.open = null;
      } else if (this.open != c.id) {
        this.wrong = problem;
      }
      done(problem);
    });
  }

  tapped(c: Choice): void {
    // one this phone cannot run says why on its card, and is not chosen; the one chosen is readied on its card
    if (c.state instanceof ChoiceState_CannotRun || c.chosen) {
      return;
    }
    if (c.place == ChoicePlace.Service && (c.key || c.asks.length > 0)) {
      this.open = this.open == c.id ? null : c.id;
    } else if (this.mode == ChoiceMode.Onboarding) {
      this.choose(c, null, new Map<string, string>(), () => {});
    } else {
      const megabytes = megabytesToFetch(c);
      AlertDialog.show({
        message: asks(this.job, c.title, megabytes),
        backgroundColor: Palette.card,
        primaryButton: {
          value: 'Cancel', fontColor: Palette.soft, action: () => {}
        },
        secondaryButton: {
          value: megabytes === null ? 'Switch' : 'Download', fontColor: Palette.ink, action: () => {
            this.choose(c, null, new Map<string, string>(), () => {});
          }
        }
      });
    }
  }

  @Builder
  extra(c: Choice) {
    Column({ space: 10 }) {
      if (c.sends !== null && (this.open == c.id || c.chosen)) {
        Text(c.sends).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.soft)
      }
      if (this.open == c.id) {
        ServiceEntry({
          radio: this.radio,
          choice: c,
          use: (key: string | null, told: Map<string, string>, done: (wrong: string | null) => void) => {
            this.choose(c, key, told, done);
          }
        })
      } else if (c.state instanceof ChoiceState_Working) {
        Column({ space: 6 }) {
          if ((c.state as ChoiceState_Working).fraction !== null) {
            Progress({ value: (c.state as ChoiceState_Working).fraction! * 100, total: 100, type: ProgressType.Linear })
              .color(Palette.ink)
              .backgroundColor(Palette.raised)
              .width('100%')
          } else {
            LoadingProgress().width(18).height(18).color(Palette.ink)
          }
          Row() {
            Text((c.state as ChoiceState_Working).label).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.soft)
              .layoutWeight(1)
            if ((c.state as ChoiceState_Working).fraction !== null) {
              Text('Stop').fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .onClick(() => this.radio!.call('It did not stop.', this.radio!.desk.stopModelFetchAsync()))
            }
          }
          .width('100%')
        }
        .alignItems(HorizontalAlign.Start)
      } else if (c.chosen) {
        Column({ space: 10 }) {
          if (c.state instanceof ChoiceState_Failed) {
            Text((c.state as ChoiceState_Failed).why).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.red)
          }
          if (c.state instanceof ChoiceState_NotReady) {
            Text((c.state as ChoiceState_NotReady).why).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.red)
          }
          // what gets it ready, in the core's words: a download, an update, another try
          if (c.action !== null) {
            Text(c.action).fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
              .onClick(() => this.choose(c, null, new Map<string, string>(), () => {}))
          }
          if (c.voices.length > 0) {
            VoiceGrid({
              radio: this.radio, choices: c.voices, chosen: c.voice, picked: (v: VoiceChoice) => {
                this.radio!.work(this.radio!.desk.chooseVoiceAsync(v.name), (w) => {
                  this.wrong = w;
                });
              }
            })
          }
          if (c.key && c.hasKey) {
            Row() {
              Blank()
              Text('Change key').fontSize(14).fontFamily(Inter.semibold).fontColor(Palette.ink)
                .onClick(() => {
                  this.open = c.id;
                })
            }
            .width('100%')
          }
        }
        .alignItems(HorizontalAlign.Start)
      }
      if (c.state instanceof ChoiceState_CannotRun) {
        Text((c.state as ChoiceState_CannotRun).why).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.quiet)
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
  }

  build() {
    Column({ space: 10 }) {
      ForEach(this.shown(), (c: Choice) => {
        ChoiceCard({
          title: c.title,
          subtitle: c.line,
          chosen: c.chosen,
          open: this.open == c.id || c.state instanceof ChoiceState_Working,
          tag: c.backup ? 'Backup' : null,
          licenseUrl: c.licenseUrl,
          openLicense: (url: string) => {
            if (this.radio !== null) {
              Platform.open(this.radio.abilityContext(), url);
            }
          },
          tapped: () => this.tapped(c)
        }) {
          this.extra(c)
        }
        // what is under a card is drawn from its choice as it was, so a card is drawn again when any of it changes:
        // the voice chosen on it, and the sample playing, too
      }, (c: Choice) => c.id + '/' + (c.licenseUrl ?? '') + (c.chosen ? '+' : '-') + stateKey(c.state) + '/' + c.voice + '/' + (this.radio?.previewing ?? ''))
      if (!this.more && this.all().some((c) => c.more && !c.chosen)) {
        Text('More services').fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink)
          .width('100%').height(36)
          .onClick(() => {
            this.more = true;
          })
      }
      ContactRow({ radio: this.radio, note: this.contact() })
      if (this.wrong !== null) {
        Text(this.wrong).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.red)
      }
    }
    .width('100%')
  }

  /** Who to write to about this job's choices, as the core says. */
  contact(): ContactNote | null {
    const r = this.radio;
    if (r === null || r.view === null || r.view.settings === null) {
      return null;
    }
    const j = r.view.settings.jobs.find((j: DeskJob) => j.job == this.job);
    return j === undefined ? null : j.contact;
  }
}

function stateKey(s: ChoiceState): string {
  if (s instanceof ChoiceState_Working) {
    const w = s as ChoiceState_Working;
    return 'w' + (w.fraction === null ? '' : Math.round(w.fraction * 100).toString()) + w.label;
  }
  if (s instanceof ChoiceState_Failed) {
    return 'f';
  }
  return s.constructor.name;
}

/** The coding tools he uses: one is chosen on the first run (`single`), and more are added in Settings. */
@ComponentV2
export struct ToolsPicker {
  @Param radio: Radio | null = null;
  @Param single: boolean = false;
  /** He has been asked which sign-in writes his summaries, and the core still asks. */
  private asked: boolean = false;
  /** The app's one radio, watched for the core asking which sign-in. */
  @Local watched: Radio = Radio.get();

  aboutToAppear(): void {
    this.askSignIn();
  }

  @Monitor('watched.view')
  viewChanged(): void {
    this.askSignIn();
  }

  /**
   * Settings: more than one of his coding tools can write his summaries with their sign-in and none is chosen for
   * it: he is asked which, once each time the core starts asking.
   */
  askSignIn(): void {
    const v = this.radio !== null ? this.radio.view : null;
    const s = v !== null ? v.settings : null;
    if (this.single || s === null || !s.summaryTool.ask) {
      this.asked = false;
      return;
    }
    if (this.asked) {
      return;
    }
    this.asked = true;
    const can = s.summaryTool.can;
    const sheets: Array<SheetInfo> = s.codingTools.filter((t: CodingTool) => can.includes(t.id))
      .map((t: CodingTool): SheetInfo => {
        const pick: SheetInfo = {
          title: t.name, action: () => {
            this.radio!.desk.setSummaryTool(t.id);
            this.radio!.refresh();
          }
        };
        return pick;
      });
    ActionSheet.show({
      title: Words.settings.whichSignIn,
      message: '',
      sheets: sheets,
      backgroundColor: Palette.card
    });
  }

  build() {
    if (this.radio !== null && this.radio.view !== null && this.radio.view.settings !== null) {
      Column({ space: 10 }) {
        ForEach(this.radio.view.settings.codingTools, (tool: CodingTool) => {
          ChoiceCard({
            title: tool.name,
            chosen: this.radio!.view!.settings!.tools.includes(tool.id),
            mark: tool.id,
            tapped: () => {
              const tools = this.radio!.view!.settings!.tools;
              const on = tools.includes(tool.id);
              let now: Array<string>;
              if (this.single) {
                now = [tool.id];
              } else if (on) {
                now = tools.filter((t) => t != tool.id);
              } else {
                now = tools.concat([tool.id]);
              }
              this.radio!.desk.setTools(now);
              this.radio!.refresh();
            }
          })
        }, (tool: CodingTool) => tool.id + (this.radio!.view!.settings!.tools.includes(tool.id) ? '+' : '-'))
        ContactRow({ radio: this.radio, note: this.radio.view.settings.toolsContact })
      }
      .width('100%')
    }
  }
}
