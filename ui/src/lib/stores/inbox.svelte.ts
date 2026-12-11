import { commands, events } from '../bindings';
import type { AppError, Inbox, InboxStatus, RepoListChange } from '../types';

/** The inbox as the backend last saw it; the backend polls, this only mirrors. */
class InboxStore {
  inbox = $state<Inbox | null>(null);
  error = $state<AppError | null>(null);
  refreshing = $state(false);
  /** How the background polling is doing. */
  status = $state<InboxStatus | null>(null);

  /** Shows what the last poll found; asks for a poll when there has been none yet. */
  async load(): Promise<void> {
    this.status = await commands.inboxStatus();
    const result = await commands.getInbox();
    if (result.status === 'error') {
      this.error = result.error;
    } else if (result.data) {
      this.inbox = result.data;
      this.error = null;
    } else {
      await this.refresh();
    }
  }

  async refresh(): Promise<void> {
    this.refreshing = true;
    this.accept(await commands.refreshInbox());
    this.status = await commands.inboxStatus();
    this.refreshing = false;
  }

  async setHidden(prId: string, hidden: boolean): Promise<void> {
    this.accept(await commands.setPrHidden(prId, hidden));
  }

  /** Only remembers the order; a review still starts from a click. */
  async setQueued(prId: string, queued: boolean): Promise<void> {
    this.accept(await commands.setPrQueued(prId, queued));
  }

  async setRepoShown(repo: string, shown: boolean): Promise<void> {
    this.accept(await commands.setRepoShown(repo, shown));
  }

  /** Changes which repositories are checked at all; the backend polls again. */
  async changeRepoList(change: RepoListChange): Promise<boolean> {
    this.refreshing = true;
    const result = await commands.changeRepoList(change);
    this.accept(result);
    this.status = await commands.inboxStatus();
    this.refreshing = false;
    return result.status === 'ok';
  }

  async listen(): Promise<() => void> {
    return events.inboxUpdated.listen(() => void this.load());
  }

  private accept(result: Awaited<ReturnType<typeof commands.refreshInbox>>): void {
    if (result.status === 'ok') {
      this.inbox = result.data;
      this.error = null;
    } else {
      this.error = result.error;
    }
  }
}

export const inbox = new InboxStore();
