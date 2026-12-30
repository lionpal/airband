// The one page: all black with the mark until the core's first view is in, then the first run until he has been
// through it, then the chat with the list of agents over it, or Settings. Inter is registered here, before anything
// is drawn with it.
import { Radio } from '../core/Radio';
import { Palette } from '../core/Theme';
import { Feed } from '../screens/Feed';
import { Drawer } from '../screens/Drawer';
import { Onboarding } from '../screens/Onboarding';
import { Settings, SettingsBack } from '../screens/Settings';
import { JoinPage } from '../screens/Join';
import { PictureWhole } from '../screens/Pictures';
import { NewAgentCard } from '../screens/NewAgent';
import { CoreAsks } from '../screens/TakeOver';
import { Lines } from '../core/Lines';
import { ContextPage } from '../screens/Context';
import { ConversationPage } from '../screens/Conversation';
import { AccountsSheet } from '../screens/Accounts';

@Entry
@ComponentV2
struct Index {
  @Local radio: Radio = Radio.get();
  @Local settings: boolean = false;
  /** How wide the window is, in vp: an unfolded phone or a tablet is wide. */
  @Local across: number = 0;

  aboutToAppear(): void {
    const font = this.getUIContext().getFont();
    font.registerFont({ familyName: 'Inter', familySrc: $rawfile('fonts/inter_regular.ttf') });
    font.registerFont({ familyName: 'Inter Medium', familySrc: $rawfile('fonts/inter_medium.ttf') });
    font.registerFont({ familyName: 'Inter SemiBold', familySrc: $rawfile('fonts/inter_semibold.ttf') });
    font.registerFont({ familyName: 'Inter Bold', familySrc: $rawfile('fonts/inter_bold.ttf') });
  }

  /**
   * Back, the swipe from the screen's edge, as the iPhone's swipe from the left: it closes the list of agents,
   * then Settings; in a team or with one agent, back to everyone; on the view of everyone, it opens the list of
   * agents (always open on a wide screen). It never puts the app away: the swipe up from the bottom does that.
   */
  onBackPress(): boolean {
    if (this.radio.pictureShown !== null) {
      this.radio.showPicture(null);
      return true;
    }
    // a question's context, then a conversation between agents, over the chat
    if (Lines.get().context !== null) {
      Lines.get().showContext(null);
      return true;
    }
    if (this.radio.view !== null && this.radio.view.thread !== null) {
      Lines.closeThread(this.radio);
      return true;
    }
    if (this.radio.liveOpen) {
      this.radio.showLive(false);
      return true;
    }
    const v = this.radio.view;
    // setting up: back a screen, as its own Back; on the first, out of the app
    if (v !== null && !this.radio.onboarded && this.radio.join === null && v.settings !== null &&
      v.settings.firstRun !== null && v.settings.firstRun.back) {
      this.radio.desk.firstRunBack();
      this.radio.refresh();
      return true;
    }
    if (v !== null && v.agentsOpen) {
      this.radio.showAgents(false);
      return true;
    }
    if (this.settings) {
      if (SettingsBack.back !== null) {
        SettingsBack.back();
      } else {
        this.settings = false;
      }
      return true;
    }
    if (v === null || !this.radio.onboarded || !this.paired()) {
      return false;
    }
    if (v.focus.room !== null || v.focus.agent !== null) {
      this.radio.look(null, null);
      return true;
    }
    if (!this.wide()) {
      this.radio.showAgents(true);
    }
    return true;
  }

  paired(): boolean {
    const v = this.radio.view;
    return v !== null && (v.paired || v.demo);
  }

  /** The teams and agents stay open down the left, and the chat has the rest, as on an iPad. */
  wide(): boolean {
    return this.paired() && this.across >= 600;
  }

  /** The New agent card, over the chat while `radio.newAgentAsk` is set. */
  @Builder
  newAgentCard() {
    if (this.radio.newAgentAsk !== null) {
      NewAgentCard({ radio: this.radio, view: this.radio.view, ask: this.radio.newAgentAsk })
    }
  }

  build() {
    Stack() {
      // the page's ground goes down to the screen's edge, under the home bar; what is on it stays above
      Column()
        .width('100%')
        .height('100%')
        .backgroundColor(this.settings && this.radio.view !== null && this.radio.onboarded ? Palette.sheet : Palette.ground)
        .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
      if (this.radio.view === null) {
        // the splash: all black with the symbol
        Image($r('app.media.mark')).width(96).height(96).borderRadius(22)
      } else if (!this.radio.onboarded) {
        Onboarding({ radio: this.radio })
      } else if (this.settings) {
        Settings({
          radio: this.radio, closed: () => {
            this.settings = false;
          }
        })
      } else {
        // the pinned panel's ground and its rule go down to the screen's edge, under the home bar, as on the iPad;
        // what is on them stays above it
        if (this.wide()) {
          Row() {
            Column().width(320).height('100%').backgroundColor(Palette.card)
            Column().width(1).height('100%').backgroundColor(Palette.raised)
          }
          .width('100%')
          .height('100%')
          .expandSafeArea([SafeAreaType.SYSTEM], [SafeAreaEdge.BOTTOM])
        }
        Row() {
          if (this.wide()) {
            Drawer({
              radio: this.radio, view: this.radio.view, pinned: true, openSettings: () => {
                this.settings = true;
              }
            })
            Column().width(1).height('100%').backgroundColor(Palette.raised)
          }
          Feed({ radio: this.radio, wide: this.wide() }).layoutWeight(1)
        }
        .width('100%')
        .height('100%')
        if (this.paired() && !this.wide()) {
          Drawer({
            radio: this.radio, view: this.radio.view, openSettings: () => {
              this.settings = true;
            }
          })
        }
        // an adding no screen of its own holds (one asked of this phone from another device): a page over all
        if (this.radio.join !== null && this.radio.joinHeld == 0) {
          JoinPage({ radio: this.radio, hold: false })
        }
        // everything behind a question, and a conversation between agents, each a page over the chat
        if (Lines.get().context !== null) {
          ContextPage({ radio: this.radio, m: Lines.get().context })
        }
        if (this.radio.view.thread !== null) {
          ConversationPage({ radio: this.radio })
        }
        // a picture shown whole, over everything
        PictureWhole({ radio: this.radio })
        // what the core asks whatever is on screen: stopping an agent, the default computer
        CoreAsks({ radio: this.radio, view: this.radio.view })
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor(Palette.ground)
    .onAreaChange((_old: Area, now: Area) => {
      this.across = now.width as number;
    })
    .bindSheet(this.radio.newAgentAsk !== null, this.newAgentCard(), {
      height: SheetSize.LARGE,
      backgroundColor: Palette.ground,
      showClose: false,
      // back goes back a page of the card before it closes it
      onWillDismiss: (action: DismissSheetAction) => {
        const ask = this.radio.newAgentAsk;
        if (action.reason == DismissReason.PRESS_BACK && ask !== null && ask.pop()) {
          return;
        }
        action.dismiss();
      },
      onDisappear: () => this.radio.closeNewAgent()
    })
    // his accounts on one computer, from a line whose failure is the account's
    .bindSheet(this.radio.accountsAsked !== null, this.accountsSheet(), {
      height: SheetSize.LARGE,
      backgroundColor: Palette.sheet,
      showClose: false,
      dragBar: true,
      onDisappear: () => {
        this.radio.accountsAsked = null;
      }
    })
  }

  @Builder
  accountsSheet() {
    AccountsSheet({
      radio: this.radio,
      opening: this.radio.accountsAsked !== null ? this.radio.accountsAsked.station : null,
      closed: () => {
        this.radio.accountsAsked = null;
      }
    })
  }
}
