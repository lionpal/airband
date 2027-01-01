// Glue between the Rust core and the screens, as RadioModel.swift is on the iPhone and Radio.kt on Android. The
// core's desk holds every paired computer as one and decides everything about the chat: what is waiting, what is
// done, where a message goes. This holds what the screens draw from (the desk's view), answers the core's host
// calls, and keeps nothing of its own but whether the app is in front of him.
import {
  Desk, DeskHost, DeskView, HostDevice, DeviceKind, RadioStatus, RadioStatus_Idle, RadioStatus_Listening,
  RadioStatus_Sending, NoteLevel, ChoiceJob, Vault, VaultRust, LinksFound, LinksFound_Found, LinksFound_Nothing,
  KeptLinks, KeptLinks_Found, KeptLinks_Nothing, KeptLinks_Unread, LinksNow, RadioStatus_Speaking, JoinView, loadCatalog, pairingLinks,
  keepPairingLinks, colours, RadioException, errorWords, MicState, MicTap, ChatMessage, ChatPicture, DeskWhole_Here, DeskMember,
  DeskRoom, Tapped, DeskOutgoing, LineMark_Unjudged, isPairingLink, VoiceChoice, DeskPoking_Failed, UploadState
} from './airband_radio';
import { backgroundTaskManager } from '@kit.BackgroundTasksKit';
import { wantAgent } from '@kit.AbilityKit';
import { audio } from '@kit.AudioKit';
import { micStartFailure, nativeVault, setWatching, stopPlaying, stopRecording, log } from 'libairband_ohos.so';
import { fileIo } from '@kit.CoreFileKit';
import { image } from '@kit.ImageKit';
import { TrayItem, Viewing, attachDir } from './Attach';
import { media } from '@kit.MediaKit';
import { deviceInfo } from '@kit.BasicServicesKit';
import { preferences } from '@kit.ArkData';
import { common } from '@kit.AbilityKit';
import { Engines } from './Engines';
import { Platform } from './Platform';
import { NewAgentAsk } from './NewAgentAsk';
import { Caption } from './Caption';

/** What a tap on a notice does, besides taking it away. */
export enum NoticeAction {
  None = 0,
  /** The phone's settings for airband, where the microphone is allowed. */
  OpenMicrophoneSettings = 1
}

/** Something he must be told, and how to take it: it goes by itself after a few seconds. */
export class Notice {
  text: string;
  level: NoteLevel;
  action: NoticeAction;

  constructor(text: string, level: NoteLevel, action: NoticeAction = NoticeAction.None) {
    this.text = text;
    this.level = level;
    this.action = action;
  }
}

/** An agent, by its id, with the team it is in. */
export class Membership {
  agent: DeskMember;
  room: DeskRoom;

  constructor(agent: DeskMember, room: DeskRoom) {
    this.agent = agent;
    this.room = room;
  }
}

/**
 * What the core calls on the host. The calls that wait (the speaker, the microphone, the vault, whether he is
 * watching) are answered in Rust by the native library and never come here; the rest arrive on ArkTS's thread,
 * queued, after the core has gone on.
 */
class Host implements DeskHost {
  private radio: Radio;

  constructor(radio: Radio) {
    this.radio = radio;
  }

  play(rate: number, pcm: Uint8Array, last: boolean): string | null {
    return null;
  }
  recordStart(rate: number): boolean {
    return false;
  }
  recordRead(): Uint8Array {
    return new Uint8Array(0);
  }
  recordStop(): void {}
  watching(): boolean {
    return this.radio.isFront();
  }
  vault(): Vault {
    return this.radio.keys;
  }

  changed(): void {
    this.radio.refreshSoon();
  }
  status(status: RadioStatus): void {
    this.radio.radioStatus = status;
    if (!(status instanceof RadioStatus_Speaking)) {
      this.radio.caption = null;
    }
    if (!(status instanceof RadioStatus_Listening) && !(status instanceof RadioStatus_Sending)) {
      this.radio.heard = '';
    }
  }
  note(text: string, level: NoteLevel): void {
    const step = text.startsWith('The microphone could not start') ? micStartFailure() : '';
    if (step.length > 0) {
      let route = 'no active input route';
      try {
        const inputs = audio.getAudioManager().getRoutingManager().getPreferredInputDeviceForCapturerInfoSync({
          source: audio.SourceType.SOURCE_TYPE_VOICE_RECOGNITION, capturerFlags: 0
        });
        if (inputs.length > 0) route = inputs[0].displayName || inputs[0].name || route;
      } catch (e) {}
      this.radio.tell(text + ' ' + step + ' (' + route + ').', level);
    } else {
      this.radio.tell(text, level);
    }
  }
  hearing(text: string): void {
    this.radio.heard = text;
    this.radio.refreshSoon();
  }
  /** The words of the clip now starting to play, and when each is said; with no words, more of the same clip's. */
  words(text: string, starts: Array<number>, atMs: Array<number>): void {
    const now = this.radio.caption;
    if (text.length == 0) {
      if (now !== null) {
        now.more(starts, atMs);
      }
      return;
    }
    this.radio.caption = new Caption(text, starts, atMs);
  }

  /** Read before the desk opens: a callback must not call back into the core on its own thread. */
  private teamColours: number = colours().teams.length;
  private osVersion: number = deviceInfo.majorVersion ?? 0;
  private osBuild: string = deviceInfo.displayVersion ?? '';

  device(): HostDevice {
    return new HostDevice(Engines.names(), 'harmonyos', this.osVersion, '', this.osBuild, this.teamColours, DeviceKind.Phone);
  }
  runModel(engine: string, folder: string, job: ChoiceJob, input: Uint8Array): Uint8Array | null {
    return Engines.run(engine, folder, job, input);
  }
}

/** He asked for his accounts on one computer, by its id (nothing when he has only one): a sheet opens on them. */
export class AccountsAsk {
  station: string | null;

  constructor(station: string | null) {
    this.station = station;
  }
}

let shared: Radio | null = null;

@ObservedV2
export class Radio {
  desk: Desk;
  keys: Vault;
  private host: Host;
  private context: common.UIAbilityContext;
  private prefs: preferences.Preferences;

  /** What the screens show, as the desk last gave it. Nothing until the first refresh. */
  @Trace view: DeskView | null = null;
  /** What he has attached and not yet sent, in the order he picked it (Attach.ets). */
  @Trace tray: TrayItem[] = [];
  /** Pictures fetched from his computers, by the picture's id, as files on the phone. */
  @Trace pictureFiles: Map<string, string> = new Map<string, string>();
  private pictureAsked: Set<string> = new Set<string>();
  /** What is shown whole over everything (screens/Pictures.ets); nothing when none is. */
  @Trace pictureShown: Viewing | null = null;
  /** The tray's files that went with a message, until the desk lets go of them. */
  private sentFiles: string[] = [];
  @Trace radioStatus: RadioStatus = new RadioStatus_Idle();
  /** What he has said so far, while he is still speaking. */
  @Trace heard: string = '';
  /** The voice whose sample is being fetched or played, by name. */
  @Trace previewing: string | null = null;
  private clip: media.AVPlayer | null = null;
  private clipFile: fileIo.File | null = null;
  @Trace notice: Notice | null = null;
  /** A device being added, as the core says it stands, or nothing. */
  @Trace join: JoinView | null = null;
  /** How many screens draw the adding themselves: none, and a page over everything shows it. */
  @Trace joinHeld: number = 0;
  /** A question's keyboard button was tapped: the screen opens the text box for it. */
  @Trace typeNow: boolean = false;
  /** He reads everything each agent wrote, not the short form, unless he closes one. */
  @Trace showWhole: boolean = false;
  /** The lines he opened (true) or folded (false) himself, by id: his choice stands over how a line starts. */
  @Trace chosenWhole: Map<string, boolean> = new Map<string, boolean>();
  /** Whether he has been through the first run on this phone. */
  @Trace onboarded: boolean = false;
  /** The New agent card, while it is open: the team it was opened from, if any (`askNewAgent`). */
  @Trace newAgentAsk: NewAgentAsk | null = null;
  /** What the voice is saying now, with when each word is said; nothing when it is not saying anything. */
  @Trace caption: Caption | null = null;
  /** While he talks to a live listening service over a slow line: how many seconds of what he said have not
   * reached it yet, as the core says. Nothing once it has caught up. */
  @Trace behind: number | null = null;
  /** The live panel is up: what the agents say and do as it comes in. */
  @Trace liveOpen: boolean = false;
  /** His accounts, asked for from a line whose failure is the account's: shown in a sheet over the chat. */
  @Trace accountsAsked: AccountsAsk | null = null;

  private front: boolean = true;
  private refreshing: boolean = false;
  private noticeTimer: number = -1;

  private constructor(context: common.UIAbilityContext) {
    this.context = context;
    this.prefs = preferences.getPreferencesSync(context, { name: 'airband' });
    this.showWhole = this.prefs.getSync('show.whole', false) as boolean;
    this.onboarded = this.prefs.getSync('onboarded', false) as boolean;
    const dir = context.filesDir + '/radio';
    if (!fileIo.accessSync(dir)) {
      fileIo.mkdirSync(dir, true);
    }
    this.host = new Host(this);
    this.keys = new VaultRust(nativeVault());
    // the newest catalogue of services and models this phone has kept, before anything is listed from it
    loadCatalog(dir);
    this.desk = Desk.open(dir, this.host);
    this.links(this.desk.linksRead(this.kept(pairingLinks(this.keys))));
  }

  /** Opened once, on ArkTS's thread, before the first screen. */
  static start(context: common.UIAbilityContext): Radio {
    if (shared === null) {
      shared = new Radio(context);
    }
    return shared;
  }

  static get(): Radio {
    if (shared === null) {
      throw new Error('the radio has not been started');
    }
    return shared;
  }

  abilityContext(): common.UIAbilityContext {
    return this.context;
  }

  isFront(): boolean {
    return this.front;
  }

  private kept(found: LinksFound): KeptLinks {
    if (found instanceof LinksFound_Found) {
      return new KeptLinks_Found((found as LinksFound_Found).links);
    }
    if (found instanceof LinksFound_Nothing) {
      return new KeptLinks_Nothing();
    }
    return new KeptLinks_Unread();
  }

  /** Do what the core said after a change to the pairings: keep the links it gives, and tell him what it says. */
  private links(now: LinksNow): string | null {
    let wrong: string | null = now.told;
    const keep = now.keep;
    if (keep !== null) {
      if (!keepPairingLinks(this.keys, keep)) {
        wrong = now.notKept;
      }
    }
    if (wrong !== null) {
      this.tell(wrong, NoteLevel.Error);
    }
    this.refresh();
    return wrong;
  }

  /** The link `airband pair` prints, opened, scanned or pasted. What was wrong, in words for him, or nothing. */
  pair(link: string): string | null {
    return this.links(this.desk.pair(link.trim()));
  }

  /** A link the app was opened with: a pairing link is taken as `airband pair` printed it. */
  opened(uri: string): void {
    if (uri.length > 0 && isPairingLink(uri)) {
      this.pair(uri);
    }
  }

  forget(computer: string): void {
    this.links(this.desk.forget(computer));
  }

  tryDemo(): void {
    this.desk.openDemo();
    this.refresh();
  }

  leaveDemo(): void {
    this.desk.leaveDemo();
    this.refresh();
  }

  setOnboarded(): void {
    this.onboarded = true;
    this.prefs.putSync('onboarded', true);
    this.prefs.flush();
  }

  keepShowWhole(on: boolean): void {
    this.showWhole = on;
    this.prefs.putSync('show.whole', on);
    this.prefs.flush();
  }

  /** The core said something changed: drawn on the next turn, once however many times it said so. */
  refreshSoon(): void {
    if (this.refreshing) {
      return;
    }
    this.refreshing = true;
    setTimeout(() => {
      this.refreshing = false;
      this.refresh();
    }, 0);
  }

  /** Ask the desk what changed, and draw it. */
  refresh(): void {
    // what the screen shows is in front of him: read, before it is drawn
    if (this.front) {
      this.desk.shown();
    }
    const change = this.desk.update();
    if (change.view !== null) {
      // a poke that did not reach some of his computers: why, for each of those
      const was = this.view;
      if (change.view.poking instanceof DeskPoking_Failed && (was === null || !(was.poking instanceof DeskPoking_Failed))) {
        this.tell((change.view.poking as DeskPoking_Failed).why.join(' '), NoteLevel.Error);
      }
      this.view = change.view;
      this.letGoOfSent(change.view);
    }
    // his words stay on screen only while the microphone is open or they are being sent: the last of them can
    // come after the status that ends it
    if (this.view !== null && this.view.mic == MicState.Shut && this.heard.length > 0 &&
      !(this.radioStatus instanceof RadioStatus_Listening) && !(this.radioStatus instanceof RadioStatus_Sending)) {
      this.heard = '';
    }
    const behindNow = this.desk.listeningBehind();
    if (behindNow !== this.behind) {
      this.behind = behindNow;
    }
    // an adding that went through: the links it gives are kept as a pairing's are
    const now = this.desk.joinView();
    this.join = now;
    if (now !== null && now.keep) {
      setTimeout(() => {
        this.links(this.desk.joinKeep());
      }, 0);
    }
  }

  /**
   * What went with a message is that message's, as the desk says: it leaves the tray at once. Its files stay on
   * the phone while the desk still holds it for that message, and are deleted after.
   */
  private letGoOfSent(v: DeskView): void {
    if (this.tray.length == 0 && this.sentFiles.length == 0 && v.uploads.length == 0) {
      return;
    }
    const sent = this.tray.filter(t => !v.uploads.some(u => u.id == t.id));
    if (sent.length > 0) {
      this.tray = this.tray.filter(t => v.uploads.some(u => u.id == t.id));
      sent.forEach(t => this.sentFiles.push(t.id));
    }
    // Attachments restored into the tray by the core (for example after Take back).
    const restored = v.uploads.filter(u => u.state == UploadState.Ready && !this.tray.some(t => t.id == u.id));
    if (restored.length > 0) {
      let nextNum = this.tray.reduce((max, t) => Math.max(max, t.number), 0) + 1;
      const added: TrayItem[] = [];
      for (const u of restored) {
        const look = u.look;
        const item = new TrayItem(
          u.id,
          u.name.length > 0 ? u.name : 'File',
          Number(u.total),
          look !== null,
          look !== null && look.video,
          nextNum++
        );
        if (look !== null) {
          item.made = look.video ? null : look.still;
          image.createImageSource(look.still).createPixelMap().then((pm: image.PixelMap) => {
            item.thumb = pm;
          }).catch(() => {});
        }
        added.push(item);
      }
      this.tray = this.tray.concat(added);
    }
    const done = this.sentFiles.filter(id => !v.held.includes(id));
    if (done.length == 0) {
      return;
    }
    this.sentFiles = this.sentFiles.filter(id => v.held.includes(id));
    for (const id of done) {
      try {
        fileIo.rmdirSync(attachDir(this, id));
      } catch (e) {
        // nothing was kept
      }
    }
  }

  /** Fetch one of a message's pictures from his computer, once; shown when it comes. */
  loadPicture(m: ChatMessage, p: ChatPicture): void {
    if (this.pictureFiles.has(p.id) || this.pictureAsked.has(p.id)) {
      return;
    }
    this.pictureAsked.add(p.id);
    this.desk.pictureAsync(m.id, p.id).then((path: string) => {
      const next = new Map<string, string>(this.pictureFiles);
      next.set(p.id, path);
      this.pictureFiles = next;
    }).catch(() => {
      // asked again when the message is next drawn
      this.pictureAsked.delete(p.id);
    });
  }

  /** Show a picture whole, or close it. */
  showPicture(shown: Viewing | null): void {
    this.pictureShown = shown;
  }

  /** The app came forward, or went away. */
  setFront(on: boolean): void {
    if (this.front == on) {
      return;
    }
    this.front = on;
    setWatching(on);
    if (on) {
      this.refresh();
      this.desk.wakeAsync().catch((e: Error): void => log('wake: ' + e.message));
    }
  }

  look(room: string | null, agent: string | null): void {
    this.desk.look(room, agent);
    this.refresh();
  }

  /** Open the New agent card, filled from `team` (a team's room id) when he is in one. */
  askNewAgent(team: string | null): void {
    this.newAgentAsk = new NewAgentAsk(team);
  }

  closeNewAgent(): void {
    this.newAgentAsk = null;
  }

  /** The core keeps the live panel's lines only while it is up. */
  showLive(open: boolean): void {
    this.desk.showLive(open);
    this.liveOpen = open;
    this.refresh();
  }

  /** He let go of the message he opened that is not in the chat. */
  closeOpening(): void {
    this.desk.closeOpening();
    this.refresh();
  }

  pick(message: string | null): void {
    this.desk.pick(message);
    this.refresh();
  }

  /** Send what he typed. His words back when nothing could take them yet. */
  send(text: string): string | null {
    const v = this.view;
    const back = this.desk.send(text, null, v === null ? null : v.focus.room, v === null ? null : v.focus.agent);
    this.refresh();
    return back;
  }

  /**
   * The big button: open the microphone, or send what he said. The core says whether the microphone opens or
   * closes, and opens the phone's audio itself. Nothing is sent because he stopped talking.
   */
  talk(re: string | null): void {
    const v = this.view;
    if (v === null) {
      return;
    }
    // not while the core says it stays shut: the listening model he chose is getting ready
    if (v.mic == MicState.Shut && !v.micOpens) {
      return;
    }
    // every way of opening the microphone asks for it first, whichever button it is
    if (v.mic == MicState.Shut && !Platform.micAllowed()) {
      Platform.withMic(this, () => this.talk(re));
      return;
    }
    const tap = this.desk.talk(re, v.focus.room, v.focus.agent);
    this.follow(tap);
  }

  /**
   * What the core said of a tap: opened, the speaker stops; closed, the microphone stops here, which ends what he
   * said and has it heard (the core waits for that, as the iPhone's closeMic).
   */
  private follow(tap: MicTap): void {
    if (tap == MicTap.Opened) {
      this.heard = '';
      stopPlaying();
    } else if (tap == MicTap.Closed) {
      stopRecording();
    }
    this.refresh();
  }

  /** He took back what he was saying: the microphone closes and nothing is sent. */
  cancelTalk(): void {
    this.desk.cancelTalk();
    stopRecording();
    this.heard = '';
    this.refresh();
  }

  recordToKeyboard(): void {
    this.follow(this.desk.recordToKeyboard());
  }

  inBox(turn: number): void {
    this.desk.inBox(turn);
  }

  typing(text: string, agent: string | null): void {
    this.desk.typing(text, agent);
    this.refresh();
  }

  /** His accounts on one computer (`station`), or on all of them: what an account's failure links to. */
  showAccounts(station: string | null): void {
    this.accountsAsked = new AccountsAsk(station);
  }

  showAgents(open: boolean): void {
    this.desk.showAgents(open);
    this.refresh();
  }

  poke(): void {
    const v = this.view;
    this.desk.poke(v === null ? null : v.focus.room);
    this.refresh();
  }

  /** Turn reading aloud on or off. Off: the core is told first, so it hands over no more sound. */
  private callTask: Promise<void> = Promise.resolve();

  setCalling(on: boolean): void {
    this.callTask = this.callTask.then(async () => {
      const context = this.abilityContext();
      if (on) {
        const open = await wantAgent.getWantAgent({
          wants: [{ bundleName: context.abilityInfo.bundleName, abilityName: context.abilityInfo.name }],
          actionType: wantAgent.OperationType.START_ABILITY, requestCode: 1,
          actionFlags: [wantAgent.WantAgentFlags.UPDATE_PRESENT_FLAG]
        });
        await backgroundTaskManager.startBackgroundRunning(context, backgroundTaskManager.BackgroundMode.AUDIO_PLAYBACK, open);
      } else {
        await backgroundTaskManager.stopBackgroundRunning(context);
      }
    }).catch((e: Error): void => { log('background call: ' + e.message); });
    this.desk.setCallMode(on);
    if (!on) {
      stopPlaying();
    }
    this.refresh();
  }

  dismiss(m: ChatMessage): void {
    this.call('It was not let go.', this.desk.dismissAsync(m.id));
  }

  pickSeveral(m: ChatMessage, picks: Array<number>): void {
    this.call('It was not sent.', this.desk.pickSeveralAsync(m.id, picks));
  }

  tap(m: ChatMessage, tapped: Tapped): void {
    this.call('It was not sent.', this.desk.tapAsync(m.id, tapped));
  }

  unsend(m: ChatMessage): void {
    this.call('It was not taken back.', this.desk.unsendAsync(m.id));
  }

  /** His words could not be placed and he has said who they are for, or let them go. */
  choose(agent: string | null): void {
    if (agent !== null) {
      this.desk.choose(agent);
    } else {
      this.desk.dropAsk();
    }
    this.refresh();
  }

  chooseAll(): void {
    this.desk.chooseAll();
    this.refresh();
  }

  sendAgain(o: DeskOutgoing): void {
    this.desk.sendAgain(o.id);
    this.refresh();
  }

  discardUnsent(o: DeskOutgoing): void {
    this.desk.discardUnsent(o.id);
    this.refresh();
  }

  discardTake(id: string): void {
    this.desk.discardTake(id);
    this.refresh();
  }

  takeAgain(id: string): void {
    this.desk.takeAgain(id);
    this.refresh();
  }

  /** Fetch what the agent actually wrote; the core keeps it (`view.whole`). */
  loadFull(m: ChatMessage): void {
    const unjudged = m.marks.some((k) => k instanceof LineMark_Unjudged);
    if (!m.long && !unjudged) {
      return;
    }
    this.desk.openWhole(m.id);
    this.refresh();
  }

  /** The words of a message whole, once fetched; as it came until then. */
  whole(m: ChatMessage): string {
    const v = this.view;
    if (v === null) {
      return m.text;
    }
    const w = v.whole.get(m.id);
    if (w !== undefined && w instanceof DeskWhole_Here) {
      return (w as DeskWhole_Here).text;
    }
    return m.text;
  }

  setChosenWhole(id: string, open: boolean): void {
    this.chosenWhole.set(id, open);
  }

  member(id: string): Membership | null {
    const v = this.view;
    if (v === null) {
      return null;
    }
    for (const room of v.rooms) {
      for (const a of room.members) {
        if (a.id == id) {
          return new Membership(a, room);
        }
      }
    }
    return null;
  }

  reconnect(): void {
    this.desk.reconnectAsync().catch((e: Error): void => log('reconnect: ' + e.message));
  }

  /** One of the core's calls that may wait on his computer: off ArkTS's thread, what went wrong told in its words. */
  call(fallback: string, work: Promise<void>): void {
    work.then(() => {
      this.refresh();
    }).catch((e: Error) => {
      if (e instanceof RadioException) {
        this.tell(errorWords((e as RadioException).error), NoteLevel.Error);
      } else {
        log(fallback + ' ' + e.message);
        this.tell(fallback, NoteLevel.Error);
      }
      this.refresh();
    });
  }

  /** The same, with what went wrong (or nothing) handed back. */
  /**
   * Hear a voice's sample, or stop it if it is the one playing. The core fetches it from where it is published,
   * so it plays before anything is downloaded; the system's player plays it (an .m4a) from a file.
   */
  preview(v: VoiceChoice): void {
    if (this.previewing == v.name) {
      this.stopClip();
      return;
    }
    this.stopClip();
    if (this.view !== null && this.view.mic != MicState.Shut) {
      this.tell('Close the microphone to hear the sample.', NoteLevel.Warning);
      return;
    }
    this.previewing = v.name;
    this.desk.voicePreviewAsync(v.preview).then(async (data: Uint8Array) => {
      if (this.previewing != v.name) {
        return;
      }
      const path = this.context.cacheDir + '/preview.m4a';
      const out = fileIo.openSync(path, fileIo.OpenMode.CREATE | fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.TRUNC);
      fileIo.writeSync(out.fd, data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength));
      fileIo.closeSync(out);
      const player = await media.createAVPlayer();
      if (this.previewing != v.name) {
        player.release();
        return;
      }
      this.clip = player;
      player.on('stateChange', (state: string) => {
        if (state == 'initialized') {
          player.prepare();
        } else if (state == 'prepared') {
          player.play();
        } else if (state == 'completed' && this.clip === player) {
          this.stopClip();
        }
      });
      player.on('error', (e: Error) => {
        log('sample: ' + e.message);
        if (this.clip === player) {
          this.stopClip();
          this.tell('The sample could not be played.', NoteLevel.Error);
        }
      });
      this.clipFile = fileIo.openSync(path, fileIo.OpenMode.READ_ONLY);
      player.fdSrc = { fd: this.clipFile.fd };
    }).catch((e: Error) => {
      if (this.previewing == v.name) {
        this.previewing = null;
        this.tell(e instanceof RadioException ? errorWords((e as RadioException).error) : 'The sample could not be fetched.', NoteLevel.Error);
      }
    });
  }

  /** The sample playing, or being fetched, stops. */
  stopClip(): void {
    this.previewing = null;
    const player = this.clip;
    this.clip = null;
    if (player !== null) {
      player.release().catch((e: Error): void => log('sample: ' + e.message));
    }
    if (this.clipFile !== null) {
      fileIo.closeSync(this.clipFile);
      this.clipFile = null;
    }
  }

  work(work: Promise<void>, done: (wrong: string | null) => void): void {
    work.then(() => {
      this.refresh();
      done(null);
    }).catch((e: Error) => {
      const wrong = e instanceof RadioException ? errorWords((e as RadioException).error) : 'That did not work. Try again.';
      this.refresh();
      done(wrong);
    });
  }

  tell(text: string, level: NoteLevel, action: NoticeAction = NoticeAction.None): void {
    const shown = new Notice(text, level, action);
    this.notice = shown;
    if (this.noticeTimer >= 0) {
      clearTimeout(this.noticeTimer);
    }
    this.noticeTimer = setTimeout(() => {
      if (this.notice === shown) {
        this.notice = null;
      }
      this.noticeTimer = -1;
    }, 6000);
  }
}
