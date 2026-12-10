// What can be done with a line in the chat beyond reading it, as RadioModel+Agents.swift and RadioModel+Takes.swift
// do it on the iPhone: delete it from this phone, send his words to another agent, open a file an agent sent, hear
// the recording of something he said, and which question's context or which conversation is open over the chat.
// The core decides everything; this holds only what is on screen and the player.
import {
  ChatFile, ChatMessage, DeskMember, DeskOutgoing, DeskVideo_Here, MicState, NoteLevel, RadioException, errorWords,
  voiceWords, DeskVoiceWords
} from './airband_radio';
import { Radio } from './Radio';
import { log } from 'libairband_ohos.so';
import { fileIo, fileUri } from '@kit.CoreFileKit';
import { media } from '@kit.MediaKit';
import { Want, wantConstant } from '@kit.AbilityKit';
import { uniformTypeDescriptor } from '@kit.ArkData';

const voice: DeskVoiceWords = voiceWords();

let shared: Lines | null = null;

@ObservedV2
export class Lines {
  /** The question whose context page is open over the chat (Answers.swift's ContextView), or nothing. */
  @Trace context: ChatMessage | null = null;
  /** The recording being fetched or played, by its take's or message's id. */
  @Trace playingTake: string | null = null;
  private player: media.AVPlayer | null = null;
  private playerFile: fileIo.File | null = null;

  static get(): Lines {
    if (shared === null) {
      shared = new Lines();
    }
    return shared;
  }

  /** Every agent he has, team by team, as the iPhone lists them to send his words to another. */
  static agents(radio: Radio): Array<DeskMember> {
    const all: Array<DeskMember> = [];
    const v = radio.view;
    if (v !== null) {
      v.rooms.forEach((room) => room.members.forEach((a) => all.push(a)));
    }
    return all;
  }

  /** Delete a line from his chat on this phone: his computers keep it. Picked, it is let go first. */
  static deleteLine(radio: Radio, id: string): void {
    if (radio.view !== null && radio.view.composer.picked == id) {
      radio.pick(null);
    }
    radio.desk.deleteLine(id);
    radio.refresh();
  }

  /** Send the words of one of his messages again, to another agent. */
  static resend(radio: Radio, m: ChatMessage, agent: DeskMember): void {
    radio.call('It was not sent.', radio.desk.resendAsync(m.id, agent.id));
  }

  /** Ask again who words that went to no one are for: the "Who is this for?" card comes back for them. */
  static pickFor(radio: Radio, o: DeskOutgoing): void {
    radio.desk.pickFor(o.id);
    radio.refresh();
  }

  /** Take over the agent a message did not reach, then send it there once. */
  static takeOverAndSend(radio: Radio, o: DeskOutgoing): void {
    radio.call('It was not taken over.', radio.desk.takeOverAndSendAsync(o.id));
  }

  /** Open the conversation a message between agents on two of his computers is part of (`view.thread`). */
  static openThread(radio: Radio, m: ChatMessage): void {
    if (m.peer === null) {
      return;
    }
    radio.desk.openThread(m.peer.thread);
    radio.refresh();
  }

  static closeThread(radio: Radio): void {
    radio.desk.closeThread();
    radio.refresh();
  }

  /** Open the page of everything behind a question, or close it. */
  showContext(m: ChatMessage | null): void {
    this.context = m;
  }

  /**
   * A file an agent sent him: opened at once when the phone has it, and otherwise fetched from his computer, with
   * how much has come in `view.files`; `opening` is told to open it once it is here.
   */
  static openFile(radio: Radio, m: ChatMessage, f: ChatFile): boolean {
    if (f.id === null || radio.view === null) {
      return false;
    }
    const got = radio.view.files.get(f.id);
    if (got !== undefined && got instanceof DeskVideo_Here) {
      Lines.show(radio, (got as DeskVideo_Here).path);
      return false;
    }
    radio.desk.openFile(m.id, f);
    radio.refresh();
    return true;
  }

  /** Hand a file on the phone to the app that opens its kind, as the iPhone's preview does. */
  static show(radio: Radio, path: string): void {
    const dot = path.lastIndexOf('.');
    let type = '*/*';
    if (dot >= 0) {
      try {
        const utd = uniformTypeDescriptor.getUniformDataTypeByFilenameExtension(path.substring(dot).toLowerCase());
        const mimes = uniformTypeDescriptor.getTypeDescriptor(utd).mimeTypes;
        if (mimes.length > 0) {
          type = mimes[0];
        }
      } catch (e) {
        // a kind the phone does not know: any app may say it opens it
      }
    }
    const want: Want = {
      action: 'ohos.want.action.viewData',
      uri: fileUri.getUriFromPath(path),
      type: type,
      flags: wantConstant.Flags.FLAG_AUTH_READ_URI_PERMISSION
    };
    radio.abilityContext().startAbility(want).catch((e: Error) => {
      log('open file: ' + e.message);
      radio.tell('No app on this phone opens this kind of file.', NoteLevel.Warning);
    });
  }

  /**
   * Play the recording of something he said (a take, or a message of his with `recording`); tapped again, stop.
   * The core hands it over as a WAV file, and the system's player plays it from the phone's cache.
   */
  playTake(radio: Radio, id: string): void {
    if (this.playingTake == id) {
      this.stopTake();
      return;
    }
    this.stopTake();
    radio.stopClip();
    if (radio.view !== null && radio.view.mic != MicState.Shut) {
      radio.tell(voice.closeMicToPlay, NoteLevel.Warning);
      return;
    }
    this.playingTake = id;
    radio.desk.takeSoundAsync(id).then(async (data: Uint8Array | null) => {
      if (this.playingTake != id) {
        return;
      }
      if (data === null) {
        this.playingTake = null;
        radio.tell(voice.recordingUnplayable, NoteLevel.Error);
        return;
      }
      const path = radio.abilityContext().cacheDir + '/take.wav';
      const out = fileIo.openSync(path, fileIo.OpenMode.CREATE | fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.TRUNC);
      fileIo.writeSync(out.fd, data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength));
      fileIo.closeSync(out);
      const player = await media.createAVPlayer();
      if (this.playingTake != id) {
        player.release();
        return;
      }
      this.player = player;
      player.on('stateChange', (state: string) => {
        if (state == 'initialized') {
          player.prepare();
        } else if (state == 'prepared') {
          player.play();
        } else if (state == 'completed' && this.player === player) {
          this.stopTake();
        }
      });
      player.on('error', (e: Error) => {
        log('take: ' + e.message);
        if (this.player === player) {
          this.stopTake();
          radio.tell(voice.recordingUnplayable, NoteLevel.Error);
        }
      });
      this.playerFile = fileIo.openSync(path, fileIo.OpenMode.READ_ONLY);
      player.fdSrc = { fd: this.playerFile.fd };
    }).catch((e: Error) => {
      if (this.playingTake == id) {
        this.playingTake = null;
        radio.tell(e instanceof RadioException ? errorWords((e as RadioException).error) : voice.recordingUnplayable,
          NoteLevel.Error);
      }
    });
  }

  /** The recording playing, or being fetched, stops. */
  stopTake(): void {
    this.playingTake = null;
    const player = this.player;
    this.player = null;
    if (player !== null) {
      player.release().catch((e: Error): void => log('take: ' + e.message));
    }
    if (this.playerFile !== null) {
      try {
        fileIo.closeSync(this.playerFile);
      } catch (e) {
        // already closed with the player
      }
      this.playerFile = null;
    }
  }

  /** Let go of something he said that did not go; its recording stops first if it is playing. */
  discardTake(radio: Radio, id: string): void {
    if (this.playingTake == id) {
      this.stopTake();
    }
    radio.discardTake(id);
  }

  /** Let go of something of his that was not delivered, the same way. */
  discardUnsent(radio: Radio, o: DeskOutgoing): void {
    if (this.playingTake == o.id) {
      this.stopTake();
    }
    radio.discardUnsent(o);
  }
}
