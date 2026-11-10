import { commands, events } from '../bindings';
import type { AppError, Run } from '../types';

/** The list of runs, kept fresh by backend events. */
class RunsStore {
  items = $state<Run[]>([]);
  error = $state<AppError | null>(null);
  /** Bumped on every backend update, so open screens know to reload. */
  revision = $state(0);

  async refresh(): Promise<void> {
    const result = await commands.listRuns();
    if (result.status === 'ok') {
      this.items = result.data;
      this.error = null;
    } else {
      this.error = result.error;
    }
  }

  /** Starts listening for background changes; returns the function that stops it. */
  async listen(): Promise<() => void> {
    return events.runUpdated.listen(() => {
      this.revision += 1;
      void this.refresh();
    });
  }
}

export const runs = new RunsStore();
