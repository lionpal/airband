// The core's native library (crates/airband-ohos): what the generated module (core/airband_radio.ets) calls.

/** How a call into the core ended: 0 with its value, 1 with its error's bytes, 2 with a message's. */
export interface CallResult {
  code: number;
  value: number | ArrayBuffer | undefined;
}

/** The core's C function `id`, on this thread. */
export const call: (id: number, args: Array<number | ArrayBuffer>) => CallResult;
/** The same, on a worker thread: for calls that may wait on his computer. */
export const callAsync: (id: number, args: Array<number | ArrayBuffer>) => Promise<CallResult>;
/** Where the core's calls on the host's objects go. */
export const init: (dispatch: (cb: number, args: Array<number | ArrayBuffer>) => CallResult) => void;
/** Whether the chat is in front of him. */
export const setWatching: (on: boolean) => void;
/** A handle to the vault the library keeps (the asset store), for VaultRust. */
export const nativeVault: () => number;
/** Drop what the speaker has queued. */
export const stopPlaying: () => void;
/** Stop the microphone: the core asks for it when a tap closes it or he cancels. */
export const stopRecording: () => void;
/** A line in the system's log. */
export const log: (line: string) => void;

export const micStartFailure: () => string;
