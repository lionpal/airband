// Settings, New agents (NewAgentsSettings.swift): what a new agent airband starts is set to, for each coding tool, on
// all his computers. Each setting is a menu of the tool's choices and "the tool's own" (nothing passed). A choice
// that lets every new agent do anything without asking is put to him first, once. Everything on the page is the
// core's (`Desk.newAgents`); the page asks his computers again as it opens.
import {
  DeskDefaultChoice, DeskDefaultSetting, DeskNewAgents, DeskToolDefaults, DeskView, RadioException, errorWords
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Palette, Inter } from '../core/Theme';
import { Glyph } from './Marks';

/** The page's title, before the core has given its own. */
export const NEW_AGENTS_TITLE: string = 'New agents';

@ComponentV2
export struct NewAgentsSettings {
  @Param radio: Radio | null = null;
  @Param view: DeskView | null = null;
  @Local page: DeskNewAgents | null = null;
  @Local wrong: string | null = null;
  /** The question being put to him, so that it is put once however often the page is drawn. */
  private putting: string = '';

  aboutToAppear(): void {
    this.read();
    const r = this.radio!;
    r.desk.loadNewAgentsAsync().then(() => {
      r.refresh();
      this.read();
    }).catch(() => {
      this.read();
    });
  }

  /** The core redraws as his computers answer: read again each time. */
  @Monitor('view')
  changed(): void {
    this.read();
  }

  read(): void {
    this.page = this.radio!.desk.newAgents();
    this.askIfAsked();
  }

  /** A default that lets every new agent do anything without asking: put to him before it is made. */
  askIfAsked(): void {
    const page = this.page;
    const asking = page !== null ? page.asking : null;
    if (asking === null) {
      this.putting = '';
      return;
    }
    const key = asking.harness + '/' + asking.setting + '/' + asking.value;
    if (key == this.putting) {
      return;
    }
    this.putting = key;
    const r = this.radio!;
    AlertDialog.show({
      title: asking.question.title,
      message: '',
      backgroundColor: Palette.card,
      autoCancel: true,
      primaryButton: { value: 'Cancel', fontColor: Palette.soft, action: () => this.cancel() },
      secondaryButton: {
        value: asking.question.yes, fontColor: Palette.red, action: () => {
          r.desk.confirmNewAgentDefaultAsync().then(() => {
            r.refresh();
            this.read();
          }).catch((e: Error) => {
            this.wrong = e instanceof RadioException ? errorWords((e as RadioException).error) : 'That did not change.';
            this.read();
          });
        }
      },
      cancel: () => this.cancel()
    });
  }

  cancel(): void {
    this.radio!.desk.cancelNewAgentDefault();
    this.radio!.refresh();
    this.read();
  }

  set(harness: string, setting: string, value: string | null): void {
    this.wrong = null;
    const r = this.radio!;
    r.desk.setNewAgentDefaultAsync(harness, setting, value).then(() => {
      r.refresh();
      this.read();
    }).catch((e: Error) => {
      this.wrong = e instanceof RadioException ? errorWords((e as RadioException).error) : 'That did not change.';
      r.refresh();
      this.read();
    });
  }

  /** The tool's own first, then its choices, the one set ticked. */
  @Builder
  choicesMenu(harness: string, s: DeskDefaultSetting) {
    Menu() {
      MenuItem({ content: s.unset })
        .selected(s.value === null)
        .selectIcon(true)
        .onClick(() => this.set(harness, s.id, null))
      ForEach(s.choices, (c: DeskDefaultChoice) => {
        MenuItem({ content: c.name })
          .selected(s.value == c.id)
          .selectIcon(true)
          .onClick(() => this.set(harness, s.id, c.id))
      }, (c: DeskDefaultChoice) => c.id + (s.value == c.id ? '*' : ''))
    }
  }

  build() {
    Scroll() {
      if (this.page !== null) {
        Column() {
          Text(this.page.about).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.soft)
            .width('100%').padding({ left: 18, right: 18, top: 14, bottom: 14 })
            .borderRadius(26).backgroundColor(Palette.sheetCard).margin({ top: 20 })
          if (this.page.note !== null) {
            Text(this.page.note).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.quiet)
              .width('100%').padding({ left: 18, right: 18, top: 14, bottom: 14 })
              .borderRadius(26).backgroundColor(Palette.sheetCard).margin({ top: 20 })
          }
          ForEach(this.page.tools, (tool: DeskToolDefaults) => {
            Text(tool.name).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.soft)
              .margin({ left: 18, top: 22, bottom: 8 })
            Column() {
              ForEach(tool.settings, (s: DeskDefaultSetting, i: number) => {
                if (i > 0) {
                  Divider().color(Palette.rule).strokeWidth(0.5).margin({ left: 18, right: 14 })
                }
                Row({ space: 10 }) {
                  Text(s.name).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.ink).maxLines(1)
                  Text(s.shown).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.soft).maxLines(1)
                    .textOverflow({ overflow: TextOverflow.Ellipsis }).textAlign(TextAlign.End).layoutWeight(1)
                  Glyph($r('app.media.ic_expand_more'), 20, Palette.soft)
                }
                .width('100%')
                .constraintSize({ minHeight: 56 })
                .padding({ left: 18, right: 12 })
                .bindMenu(this.choicesMenu(tool.harness, s))
              }, (s: DeskDefaultSetting) => s.id + '=' + (s.value ?? '') + s.shown)
            }
            .width('100%')
            .borderRadius(26)
            .backgroundColor(Palette.sheetCard)
            .clip(true)
          }, (tool: DeskToolDefaults) => tool.harness + ':' +
            tool.settings.map((s) => s.id + '=' + (s.value ?? '')).join(','))
          if (this.wrong !== null) {
            Text(this.wrong).fontSize(15).fontFamily(Inter.regular).fontColor(Palette.ask)
              .width('100%').padding({ left: 18, right: 18, top: 14, bottom: 14 })
              .borderRadius(26).backgroundColor(Palette.sheetCard).margin({ top: 20 })
          }
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding({ left: 16, right: 16, top: 0, bottom: 64 })
      }
    }
    .width('100%')
    .align(Alignment.Top)
    .scrollBar(BarState.Off)
  }
}
