import { commands, events } from '../bindings';
import type { AppError, RunSummary } from '../types';

/** The list of runs, kept fresh by backend events. */
class RunsStore {
  items = $state<RunSummary[]>([]);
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
    const changed = () => {
      this.revision += 1;
      void this.refresh();
    };
    const stops = await Promise.all([events.runUpdated.listen(changed), events.runsChanged.listen(changed)]);
    return () => stops.forEach((stop) => stop());
  }
}

export const runs = new RunsStore();
