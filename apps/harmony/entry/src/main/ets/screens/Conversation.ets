// A conversation between agents on two of his computers, opened from one of its messages in the chat
// (Conversation.swift): who asked whom, each message in order, and where a task with no answer stands. The core
// fetches it and keeps it current while it is open (`view.thread`); closing it lets it go.
import {
  DeskThread, DeskThreadState_Failed, DeskThreadState_Here, PeerState, ThreadTurn
} from '../core/airband_radio';
import { Radio } from '../core/Radio';
import { Lines } from '../core/Lines';
import { Palette, Inter, Words } from '../core/Theme';
import { Prose } from './Prose';

/** How a task with no answer stands, in a word. */
function stateWords(state: PeerState): string {
  switch (state) {
    case PeerState.Waiting:
      return 'Waiting';
    case PeerState.Working:
      return 'Working';
    case PeerState.Done:
      return 'Done';
    case PeerState.Failed:
      return 'Failed';
    case PeerState.Stopped:
      return 'Stopped';
    default:
      return 'Turned down';
  }
}

@ComponentV2
export struct ConversationPage {
  @Param radio: Radio | null = null;

  thread(): DeskThread | null {
    return this.radio === null || this.radio.view === null ? null : this.radio.view.thread;
  }

  turns(): Array<ThreadTurn> {
    const t = this.thread();
    return t !== null && t.state instanceof DeskThreadState_Here ? (t.state as DeskThreadState_Here).turns : [];
  }

  /** The two agents talking, by the first message: who asked, then who was asked. */
  title(): string {
    const all = this.turns();
    return all.length == 0 ? Words.feed.conversation : all[0].from_.agent + ' and ' + all[0].to.agent;
  }

  build() {
    if (this.radio !== null && this.thread() !== null) {
      Column() {
        Stack() {
          Text(this.title()).fontSize(17).fontFamily(Inter.semibold).fontColor(Palette.ink).maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis }).padding({ left: 70, right: 70 })
          Row() {
            Blank()
            Text(Words.feed.done).fontSize(17).fontFamily(Inter.regular).fontColor(Palette.soft)
              .padding({ left: 16, right: 16 })
              .height(44)
              .onClick(() => Lines.closeThread(this.radio!))
          }
          .width('100%')
        }
        .width('100%')
        .height(52)
        if (this.thread()!.state instanceof DeskThreadState_Here) {
          Scroll() {
            Column({ space: 18 }) {
              ForEach(this.turns(), (t: ThreadTurn) => {
                Column({ space: 6 }) {
                  Text(t.from_.computer + ' · ' + t.from_.agent + ' → ' + t.to.computer + ' · ' + t.to.agent)
                    .fontSize(13).fontFamily(Inter.semibold).fontColor(Palette.quiet)
                  Prose({ text: t.text, textSize: 17, colour: Palette.ink, selectable: true })
                  if (t.state !== null) {
                    Text(stateWords(t.state)).fontSize(13).fontFamily(Inter.regular).fontColor(Palette.dim)
                  }
                }
                .width('100%')
                .alignItems(HorizontalAlign.Start)
              }, (t: ThreadTurn) => t.id + '/' + t.text.length + '/' + (t.state ?? ''))
            }
            .width('100%')
            .constraintSize({ maxWidth: 640 })
            .alignItems(HorizontalAlign.Start)
            .padding({ left: 18, right: 18, top: 14, bottom: 14 })
          }
          .layoutWeight(1)
          .width('100%')
          .align(Alignment.Top)
          .scrollBar(BarState.Off)
        } else if (this.thread()!.state instanceof DeskThreadState_Failed) {
          Column({ space: 12 }) {
            Text(Words.feed.conversationFailed + ' ' + (this.thread()!.state as DeskThreadState_Failed).why)
              .fontSize(15).fontFamily(Inter.regular).fontColor(Palette.ask).textAlign(TextAlign.Center)
            Text(Words.feed.tryAgain).fontSize(15).fontFamily(Inter.semibold).fontColor(Palette.ink)
              .onClick(() => {
                this.radio!.desk.openThread(this.thread()!.id);
                this.radio!.refresh();
              })
          }
          .layoutWeight(1)
          .width('100%')
          .padding(24)
          .justifyContent(FlexAlign.Center)
        } else {
          Column() {
            LoadingProgress().width(32).height(32).color(Palette.quiet)
          }
          .layoutWeight(1)
          .width('100%')
          .justifyContent(FlexAlign.Center)
        }
      }
      .width('100%')
      .height('100%')
      .backgroundColor(Palette.ground)
    }
  }
}
