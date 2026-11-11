<script lang="ts">
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import type { ComposeChange, Decision, FindingView, Severity } from '../../lib/types';
  import { tip } from '../../shared/actions/tooltip';
  import InfoTip from '../../shared/components/InfoTip.svelte';
  import FindingCard from './FindingCard.svelte';

  type Props = {
    findings: FindingView[];
    editable: boolean;
    acceptedCount: number;
    onchange: (change: ComposeChange) => void;
    /// Asks for the publish preview; the keyboard shortcut lives with the other ones here.
    onpreview: () => void;
  };
  const { findings, editable, acceptedCount, onchange, onpreview }: Props = $props();

  type Filter = Severity | 'all';
  type FilterOption = { value: Filter; label: MessageKey };
  const FILTERS: FilterOption[] = [
    { value: 'all', label: 'filterAll' },
    { value: 'CRITICAL', label: 'severityCritical' },
    { value: 'WARNING', label: 'severityWarning' },
    { value: 'SUGGESTION', label: 'severitySuggestion' },
  ];

  let filter = $state<Filter>('all');
  let current = $state(0);
  let cards = $state<(FindingCard | null)[]>([]);
  let articles = $state<(HTMLElement | null)[]>([]);

  const shown = $derived(filter === 'all' ? findings : findings.filter((item) => item.finding.severity === filter));
  const pendingShown = $derived(shown.filter((item) => item.decision === 'pending'));
  const pending = $derived(findings.filter((item) => item.decision === 'pending').length);
  const dismissed = $derived(findings.filter((item) => item.decision === 'dismissed').length);

  function count(value: Filter): number {
    return value === 'all' ? findings.length : findings.filter((item) => item.finding.severity === value).length;
  }

  function decideShown(decision: Decision) {
    onchange({ kind: 'decideMany', findings: pendingShown.map((item) => item.finding.id), decision });
  }

  function move(step: number) {
    if (shown.length === 0) {
      return;
    }
    current = Math.min(Math.max(current + step, 0), shown.length - 1);
    articles[current]?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }

  function decide(decision: Decision) {
    const item = shown[current];
    if (item) {
      onchange({
        kind: 'decide',
        finding: item.finding.id,
        decision: item.decision === decision ? 'pending' : decision,
      });
    }
  }

  // Keys work anywhere on the screen except while typing.
  function onkey(event: KeyboardEvent) {
    const target = event.target;
    const typing =
      target instanceof HTMLElement && (target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName));
    if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
      event.preventDefault();
      onpreview();
      return;
    }
    if (typing || event.metaKey || event.ctrlKey || event.altKey || !editable) {
      return;
    }
    const actions: Record<string, () => void> = {
      j: () => move(1),
      k: () => move(-1),
      a: () => decide('accepted'),
      d: () => decide('dismissed'),
      e: () => cards[current]?.toggleEditing(),
    };
    // The physical key, so the shortcuts work with any keyboard layout.
    const key = event.code.startsWith('Key') ? event.code.slice(3).toLowerCase() : '';
    const action = actions[key];
    if (action) {
      event.preventDefault();
      action();
    }
  }

  $effect(() => {
    if (current >= shown.length) {
      current = Math.max(shown.length - 1, 0);
    }
  });
</script>

<svelte:window onkeydown={onkey} />

<div class="block">
  <div class="top">
    <p class="section-title">{t('findingsTitle')} · {findings.length} <InfoTip text={t('findingsHint')} /></p>
    {#if editable && findings.length > 0}
      <p class="hint">
        {acceptedCount}
        {t('acceptedCount')} · {dismissed}
        {t('dismissedCount')} · <strong>{pending} {t('pendingCount')}</strong>
      </p>
    {/if}
  </div>

  {#if findings.length > 0}
    <div class="tools">
      <div class="filters" role="group" aria-label={t('filterLabel')}>
        {#each FILTERS as option (option.value)}
          {@const n = count(option.value)}
          <button
            type="button"
            class="chip {option.value}"
            aria-pressed={filter === option.value}
            disabled={n === 0 && option.value !== 'all'}
            onclick={() => (filter = option.value)}
          >
            {t(option.label)} <span class="n">{n}</span>
          </button>
        {/each}
      </div>
      {#if editable}
        <div class="bulk">
          <button
            type="button"
            class="soft"
            disabled={pendingShown.length === 0}
            use:tip={t('acceptShownHint')}
            onclick={() => decideShown('accepted')}
          >
            {t('acceptShown')} ({pendingShown.length})
          </button>
          <button
            type="button"
            disabled={pendingShown.length === 0}
            use:tip={t('dismissShownHint')}
            onclick={() => decideShown('dismissed')}
          >
            {t('dismissShown')}
          </button>
        </div>
      {/if}
    </div>
    {#if editable}
      <p class="keys hint">
        {t('keysLabel')}
        <kbd>J</kbd><kbd>K</kbd>
        {t('keysMove')} · <kbd>A</kbd>
        {t('accept')} · <kbd>D</kbd>
        {t('dismiss')} · <kbd>E</kbd>
        {t('editText')} · <kbd>⌘</kbd><kbd>↵</kbd>
        {t('keysPreview')}
      </p>
    {/if}
  {:else}
    <p class="card hint">{t('noFindings')}</p>
  {/if}

  {#each shown as item, index (item.finding.id)}
    <div bind:this={articles[index]} class="slot" class:current={editable && index === current}>
      <FindingCard bind:this={cards[index]} {item} {editable} {onchange} onfocus={() => (current = index)} />
    </div>
  {/each}
</div>

<style>
  .block {
    display: grid;
    gap: 8px;
  }

  .top,
  .tools {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .filters,
  .bulk {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .chip {
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 12.5px;
    color: var(--muted);
  }

  .chip[aria-pressed='true'] {
    color: var(--fg);
    border-color: var(--accent);
    background: var(--accent-bg);
    font-weight: 600;
  }

  .n {
    opacity: 0.7;
    margin-left: 2px;
  }

  .keys {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
  }

  kbd {
    font-family: var(--mono);
    font-size: 11px;
    padding: 0 5px;
    border: 1px solid var(--border-strong);
    border-bottom-width: 2px;
    border-radius: 4px;
    color: var(--fg);
  }

  .slot {
    border-radius: var(--radius);
    scroll-margin: 16px 0 120px;
  }

  /* The finding the keys act on. */
  .slot.current {
    box-shadow: 0 0 0 2px var(--accent-bg), 0 0 0 1px var(--accent);
  }
</style>
