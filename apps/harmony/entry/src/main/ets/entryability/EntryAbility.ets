// The app's one ability: it starts the radio before the first screen, hands it the links the app is opened with, and
// tells it whether the app is in front of him.
import { AbilityConstant, ConfigurationConstant, UIAbility, Want } from '@kit.AbilityKit';
import { window } from '@kit.ArkUI';
import { Radio } from '../core/Radio';
import { Palette } from '../core/Theme';
import { log } from 'libairband_ohos.so';

export default class EntryAbility extends UIAbility {
  onCreate(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    // dark always, as the iPhone's app: the system's own dialogs and menus too, whatever the phone is set to
    this.context.getApplicationContext().setColorMode(ConfigurationConstant.ColorMode.COLOR_MODE_DARK);
    Radio.start(this.context);
    this.opened(want);
  }

  onNewWant(want: Want, launchParam: AbilityConstant.LaunchParam): void {
    this.opened(want);
  }

  /** A pairing link the app was opened with (airband://...), taken as `airband pair` printed it. */
  private opened(want: Want): void {
    if (want.uri !== undefined && want.uri.length > 0) {
      Radio.get().opened(want.uri);
    }
  }

  onWindowStageCreate(windowStage: window.WindowStage): void {
    windowStage.loadContent('pages/Index', (err) => {
      if (err.code) {
        log('loadContent: ' + JSON.stringify(err));
        return;
      }
      const win = windowStage.getMainWindowSync();
      // black behind everything, light words in the status bar, as the iPhone's dark app
      win.setWindowBackgroundColor(Palette.ground);
      win.setWindowSystemBarProperties({
        statusBarColor: Palette.ground,
        statusBarContentColor: '#FFFFFF',
        navigationBarColor: Palette.ground,
        navigationBarContentColor: '#FFFFFF'
      }).catch((e: Error): void => log('system bars: ' + e.message));
    });
  }

  onForeground(): void {
    Radio.get().setFront(true);
  }

  onBackground(): void {
    Radio.get().setFront(false);
  }
}
