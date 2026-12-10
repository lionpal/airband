// What the phone itself does for the screens: read a code with the camera, ask for the microphone, copy and share
// words, open a web page, and make sure it is him holding the phone. Nothing here decides anything; the core does.
import { scanBarcode, scanCore } from '@kit.ScanKit';
import { systemShare } from '@kit.ShareKit';
import { uniformTypeDescriptor } from '@kit.ArkData';
import { abilityAccessCtrl, bundleManager, common, Permissions, Want } from '@kit.AbilityKit';
import { pasteboard } from '@kit.BasicServicesKit';
import { userAuth } from '@kit.UserAuthenticationKit';
import { cryptoFramework } from '@kit.CryptoArchitectureKit';
import { NoteLevel, isJoinCode } from './airband_radio';
import { Radio, NoticeAction } from './Radio';
import { log } from 'libairband_ohos.so';

const MICROPHONE: Permissions = 'ohos.permission.MICROPHONE';

export class Platform {
  /**
   * The system's code reader, full screen (Scan Kit needs no camera permission of the app's own). A code to add a
   * device starts the adding, shown where the code was read; anything else is taken as a pairing link.
   */
  static scan(radio: Radio): void {
    const options: scanBarcode.ScanOptions = {
      scanTypes: [scanCore.ScanType.QR_CODE],
      enableMultiMode: false,
      enableAlbum: true
    };
    scanBarcode.startScanForResult(radio.abilityContext(), options).then((result: scanBarcode.ScanResult) => {
      Platform.scanned(radio, result.originalValue);
    }).catch((e: Error) => {
      // closing the reader is not something to tell him about
      log('scan: ' + e.message);
    });
  }

  static scanned(radio: Radio, text: string): void {
    if (isJoinCode(text)) {
      radio.desk.joinScan(text);
      radio.refresh();
      return;
    }
    const wrong = radio.pair(text);
    if (wrong !== null) {
      radio.tell(wrong, NoteLevel.Error);
    }
  }

  private static tokenId(): number {
    const info = bundleManager.getBundleInfoForSelfSync(bundleManager.BundleFlag.GET_BUNDLE_INFO_WITH_APPLICATION);
    return info.appInfo.accessTokenId;
  }

  static micAllowed(): boolean {
    const at = abilityAccessCtrl.createAtManager();
    return at.checkAccessTokenSync(Platform.tokenId(), MICROPHONE) == abilityAccessCtrl.GrantStatus.PERMISSION_GRANTED;
  }

  /** Run `then` once the microphone is his to use: asked the first time, told how to allow it if he said no. */
  static withMic(radio: Radio, then: () => void): void {
    if (Platform.micAllowed()) {
      then();
      return;
    }
    const at = abilityAccessCtrl.createAtManager();
    at.requestPermissionsFromUser(radio.abilityContext(), [MICROPHONE]).then((r) => {
      if (r.authResults.length > 0 && r.authResults[0] == 0) {
        then();
      } else {
        radio.tell('Allow the microphone for airband in Settings to talk.', NoteLevel.Warning,
          NoticeAction.OpenMicrophoneSettings);
      }
    }).catch((e: Error): void => log('microphone: ' + e.message));
  }

  /** The phone's settings for airband, where the microphone is allowed. */
  static openMicrophoneSettings(radio: Radio): void {
    const context = radio.abilityContext();
    const want: Want = {
      bundleName: 'com.huawei.hmos.settings',
      abilityName: 'com.huawei.hmos.settings.MainAbility',
      uri: 'application_info_entry',
      parameters: { pushParams: context.abilityInfo.bundleName }
    };
    context.startAbility(want).catch((e: Error): void => log('settings: ' + e.message));
  }

  /** Put words on the clipboard. Writing needs no leave; reading does, which is why pasting goes through a button. */
  static copy(text: string): void {
    const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, text);
    pasteboard.getSystemPasteboard().setData(data).catch((e: Error): void => log('copy: ' + e.message));
  }

  /** The text on the clipboard, read after he tapped the system's paste button (which is what allows it). */
  static pasted(): string {
    try {
      const data = pasteboard.getSystemPasteboard().getDataSync();
      return data.getPrimaryText() ?? '';
    } catch (e) {
      return '';
    }
  }

  /** The system's share sheet with words in it: to send a link to his computer. */
  static share(context: common.UIAbilityContext, text: string): void {
    const data: systemShare.SharedData = new systemShare.SharedData({ utd: uniformTypeDescriptor.UniformDataType.PLAIN_TEXT, content: text });
    const controller: systemShare.ShareController = new systemShare.ShareController(data);
    controller.show(context, {
      previewMode: systemShare.SharePreviewMode.DEFAULT,
      selectionMode: systemShare.SelectionMode.SINGLE
    }).catch((e: Error) => {
      log('share: ' + e.message);
      Platform.copy(text);
    });
  }

  static open(context: common.UIAbilityContext, url: string): void {
    context.openLink(url).catch((e: Error): void => log('open: ' + e.message));
  }

  /**
   * Make sure it is him: his face, fingerprint or the phone's code, as the phone asks for it. `done(true)` when it
   * was; a phone with no lock lets it through, as the iPhone does.
   */
  static owner(title: string, done: (ok: boolean) => void): void {
    try {
      const challenge = cryptoFramework.createRandom().generateRandomSync(16).data;
      const param: userAuth.AuthParam = {
        challenge: challenge,
        authType: [userAuth.UserAuthType.PIN, userAuth.UserAuthType.FACE, userAuth.UserAuthType.FINGERPRINT],
        authTrustLevel: userAuth.AuthTrustLevel.ATL1
      };
      const widget: userAuth.WidgetParam = { title: title };
      const auth = userAuth.getUserAuthInstance(param, widget);
      auth.on('result', {
        onResult(result: userAuth.UserAuthResult) {
          done(result.result == userAuth.UserAuthResultCode.SUCCESS);
        }
      });
      auth.start();
    } catch (e) {
      // no lock set on the phone: nothing to check against
      log('owner: ' + JSON.stringify(e));
      done(true);
    }
  }
}
