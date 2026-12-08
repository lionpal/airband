// His accounts on each computer, as RadioModel+Agents.swift keeps them (`accounts`, `loadAccounts`, `useAccount`):
// read from every computer when the accounts page opens, and one computer's sessions moved to another of its
// accounts when he says so. Everything about how is the computer's business; this only holds what it last said.
import { AccountEntry, AccountLimit, RadioException, StationAccounts, errorWords } from './airband_radio';
import { Radio } from './Radio';

@ObservedV2
export class AccountsState {
  /** Each computer's accounts, as last read. */
  @Trace accounts: Array<StationAccounts> = [];
  /** A read is on its way. */
  @Trace loading: boolean = false;
  /** The account being switched to, as `station/id`, while it is. */
  @Trace switching: string | null = null;
  /** What went wrong with the last switch. */
  @Trace problem: string | null = null;

  /** Read every computer's accounts. `fresh` asks each computer to check the allowances again now. */
  load(radio: Radio, fresh: boolean): void {
    const v = radio.view;
    if (v === null || !v.paired || this.loading) {
      return;
    }
    this.loading = true;
    radio.desk.accountsAsync(fresh).then((got: Array<StationAccounts>) => {
      this.accounts = got;
      this.loading = false;
    }).catch(() => {
      this.loading = false;
    });
  }

  /** Move one computer's sessions to another of its accounts. */
  use(radio: Radio, station: string, a: AccountEntry): void {
    if (this.switching !== null || a.live) {
      return;
    }
    this.switching = station + '/' + a.id;
    this.problem = null;
    radio.desk.useAccountAsync(station, a.harness, a.id).then((now: StationAccounts) => {
      this.switching = null;
      this.accounts = this.accounts.map((s: StationAccounts) => s.station == station ? now : s);
      radio.refresh();
    }).catch((e: Error) => {
      this.switching = null;
      this.problem = e instanceof RadioException ? errorWords((e as RadioException).error) : 'It did not switch.';
      radio.refresh();
    });
  }
}

/** The one the app keeps while it runs: the pages come and go, what was read stays. */
export const accounts: AccountsState = new AccountsState();

/** The first of its windows with nothing left, by how much of it is used. */
export function usedUp(a: AccountEntry): AccountLimit | null {
  const l = a.limits.find((l: AccountLimit) => l.used >= 1);
  return l === undefined ? null : l;
}

const DAYS: Array<string> = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];

/** When an allowance starts again, as the iPhone writes it: "Tue 3:05 PM". */
export function resetsWords(ms: number): string {
  const d = new Date(ms);
  const h = d.getHours();
  const m = d.getMinutes();
  const mm = (m < 10 ? '0' : '') + m.toString();
  const h12 = h % 12 == 0 ? 12 : h % 12;
  return DAYS[d.getDay()] + ' ' + h12.toString() + ':' + mm + ' ' + (h < 12 ? 'AM' : 'PM');
}
