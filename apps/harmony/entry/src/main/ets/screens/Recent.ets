// His photos, newest first, in a row across the top of the + panel (AttachTray.swift's RecentStrip): the system's
// own picker, embedded, which draws its cells and the camera at its start. It runs apart from the app and hands
// over only what he taps, so nothing is asked of him to see his library. A tap attaches that one at once, the way
// one picked from the whole library is; a photo taken with its camera is attached the same way.

import {
  PhotoPickerComponent, PickerController, PickerOptions, DataType, ItemInfo, ItemType, ClickType, PickerOrientation,
  SelectMode, PickerColorMode, ReminderMode, SingleLineConfig
} from '@kit.MediaLibraryKit';
import { Radio } from '../core/Radio';
import { attachMedia, pickableTypes, rules } from '../core/Attach';
import { Palette } from '../core/Theme';

/** A V1 component: the system's picker is one, and takes its controller as V1 state. */
@Component
export struct RecentStrip {
  radio: Radio | null = null;
  done: () => void = () => {};
  @State controller: PickerController = new PickerController();
  options: PickerOptions = RecentStrip.made();
  /** What was attached already, so a tap that comes back as picked too is not attached twice. */
  private taken: Set<string> = new Set<string>();

  static made(): PickerOptions {
    const o = new PickerOptions();
    o.MIMEType = pickableTypes();
    o.maxSelectNumber = Math.max(1, rules().recentAtOnce);
    o.selectMode = SelectMode.MULTI_SELECT;
    o.isPhotoTakingSupported = true;
    o.isSearchSupported = false;
    o.orientation = PickerOrientation.HORIZONTAL;
    o.backgroundColor = Palette.card;
    o.maxSelectedReminderMode = ReminderMode.NONE;
    // one row, dark as the app: what a phone older than HarmonyOS 6 does not have, it goes without
    try {
      const line = new SingleLineConfig();
      line.itemGap = 4;
      o.singleLineConfig = line;
      o.uiComponentColorMode = PickerColorMode.DARK;
    } catch (e) {
      // a grid that scrolls sideways, as tall as the row
    }
    return o;
  }

  /** One he tapped, or took with the camera: in the tray, and the panel closes. */
  take(uri: string): void {
    if (this.radio === null || uri.length == 0 || this.taken.has(uri)) {
      return;
    }
    this.taken.add(uri);
    attachMedia(this.radio, [uri]);
    this.controller.setData(DataType.SET_SELECTED_URIS, []);
    this.done();
  }

  build() {
    PhotoPickerComponent({
      pickerOptions: this.options,
      pickerController: this.controller,
      // the camera opens; a picture tapped is picked, and attached once the picker hands it over
      onItemClicked: (item: ItemInfo, click: ClickType): boolean => {
        if (item.itemType == ItemType.CAMERA) {
          return true;
        }
        return click == ClickType.SELECTED;
      },
      onSelect: (uri: string) => this.take(uri)
    })
      .width('100%')
      .height(92)
      .borderRadius(16)
      .clip(true)
  }
}
