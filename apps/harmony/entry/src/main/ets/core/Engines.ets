// The engines this phone runs models with itself, for the core's `device` and `run_model`: the seam where running
// listening and voice models on the phone's own chips (NNRt, MindSpore Lite, the NPU) comes in. Until then there
// are none, and the core offers only models it runs itself or services.
import { ChoiceJob } from './airband_radio';

export class Engines {
  /** The engines, by the names the catalogue's model rows give. */
  static names(): Array<string> {
    return [];
  }

  /**
   * Run a model with one of `names()`: for listening `input` is 16-bit mono PCM at 16 kHz and the answer is the
   * words as UTF-8; for a voice it is JSON and the answer is the sound. Nothing when this phone cannot.
   */
  static run(engine: string, folder: string, job: ChoiceJob, input: Uint8Array): Uint8Array | null {
    return null;
  }
}
