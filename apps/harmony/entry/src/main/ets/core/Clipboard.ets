// What he copied (Paste.swift): the core is told what the clipboard holds without it being read, as the app comes
// forward and whenever the clipboard changes, and says when the way to paste shows. The clipboard is read only
// when he taps the system's own paste button (screens/Paste.ets), so the phone never asks to allow pasting.

import { pasteboard } from '@kit.BasicServicesKit';
import { ApplicationStateChangeCallback } from '@kit.AbilityKit';
import { Radio } from './Radio';
import { log } from 'libairband_ohos.so';

let watching: boolean = false;
/** The changes counted here, where the system cannot say its own count. */
let counted: number = 0;

/** How many times the clipboard has changed, as the system counts, or as counted here. */
function changeCount(): number {
  try {
    return pasteboard.getSystemPasteboard().getChangeCount();
  } catch (e) {
    return counted;
  }
}

/** Tell the core what the clipboard holds, without reading it: its change count, and whether it holds text or a link. */
export function checkClipboard(radio: Radio): void {
  try {
    const board = pasteboard.getSystemPasteboard();
    const text = board.hasDataType(pasteboard.MIMETYPE_TEXT_PLAIN) || board.hasDataType(pasteboard.MIMETYPE_TEXT_URI);
    radio.desk.clipboard(changeCount(), text);
    radio.refresh();
  } catch (e) {
    log('clipboard: ' + String(e));
  }
}

/** Watch the clipboard from now on: once, however many screens ask. */
export function watchClipboard(radio: Radio): void {
  if (watching) {
    return;
  }
  watching = true;
  try {
    pasteboard.getSystemPasteboard().on('update', () => {
      counted += 1;
      checkClipboard(radio);
    });
  } catch (e) {
    log('clipboard: ' + String(e));
  }
  // copied something while away: the paste button shows
  const back: ApplicationStateChangeCallback = {
    onApplicationForeground: () => checkClipboard(radio),
    onApplicationBackground: () => {}
  };
  radio.abilityContext().getApplicationContext().on('applicationStateChange', back);
  checkClipboard(radio);
}

/** He tapped paste: what the clipboard held goes with his next message. */
export async function pasteNow(radio: Radio): Promise<void> {
  const data = await pasteboard.getSystemPasteboard().getData();
  const parts: string[] = [];
  for (let i = 0; i < data.getRecordCount(); i++) {
    const record = data.getRecordAt(i);
    // text, or a link copied on its own (some apps put only the link on the clipboard)
    const text = record.plainText ?? '';
    if (text.length > 0) {
      parts.push(text);
    } else if ((record.uri ?? '').length > 0) {
      parts.push(record.uri);
    }
  }
  if (parts.length > 0) {
    radio.desk.paste(parts.join('\n'), changeCount());
    radio.refresh();
  }
}

/** He put what the clipboard holds aside: the paste button goes until it changes. */
export function putPasteAside(radio: Radio): void {
  radio.desk.putPasteAside(changeCount());
  radio.refresh();
}

/** He took what he pasted off its chip. */
export function unpaste(radio: Radio): void {
  radio.desk.unpaste();
  radio.refresh();
}
