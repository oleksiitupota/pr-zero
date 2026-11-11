<script lang="ts">
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';

  const STORAGE_KEY = 'pr-zero.how-it-works.closed';
  const steps: MessageKey[] = ['howStep1', 'howStep2', 'howStep3', 'howStep4'];

  // A per-device convenience; the card simply comes back if the storage is not available.
  function wasClosed(): boolean {
    try {
      return localStorage.getItem(STORAGE_KEY) === '1';
    } catch {
      return false;
    }
  }

  let closed = $state(wasClosed());

  function close() {
    closed = true;
    try {
      localStorage.setItem(STORAGE_KEY, '1');
    } catch {
      // Nothing to do: the card is closed for this window at least.
    }
  }
</script>

{#if !closed}
  <aside class="card">
    <div class="top">
      <p class="section-title">{t('howTitle')}</p>
      <button type="button" class="ghost" onclick={close}>{t('howClose')}</button>
    </div>
    <ol>
      {#each steps as step, index (step)}
        <li>
          <span class="number">{index + 1}</span>
          <span>{t(step)}</span>
        </li>
      {/each}
    </ol>
    <p class="hint">{t('howPromise')} {t('howTips')}</p>
  </aside>
{/if}

<style>
  aside {
    display: grid;
    gap: 10px;
  }

  .top {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .top button {
    padding: 0 6px;
    font-size: 12px;
  }

  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 10px;
  }

  li {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    font-size: 13px;
  }

  .number {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 12px;
    font-weight: 700;
    background: var(--accent-bg);
    color: var(--accent);
  }
</style>
