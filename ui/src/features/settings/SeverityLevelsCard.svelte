<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { levelName } from '../../lib/i18n/labels';
  import type { PostedAs, SeverityLevel } from '../../lib/types';

  type Props = {
    levels: SeverityLevel[];
    onsave: (levels: SeverityLevel[]) => void;
    onreset: () => void;
  };
  const { levels, onsave, onreset }: Props = $props();

  /** A level as typed; an empty name means the usual label for the id. */
  type Draft = {
    id: string;
    name: string;
    description: string;
    blocksMerge: boolean;
    postedAs: PostedAs;
    checked: boolean;
  };
  type PostedOption = { value: PostedAs; label: MessageKey };
  const POSTED: PostedOption[] = [
    { value: 'thread', label: 'levelsThread' },
    { value: 'summary', label: 'levelsSummary' },
  ];

  function toDraft(level: SeverityLevel): Draft {
    return { ...level, name: level.name ?? '' };
  }

  let drafts = $state<Draft[]>([]);
  // Which levels show their fields; the rest are one line each.
  let opened = $state<boolean[]>([]);
  // Saving another setting hands back the same levels; only a real change restarts the editing.
  const stored = $derived(JSON.stringify(levels.map(toDraft)));
  $effect(() => {
    void stored;
    drafts = untrack(() => levels.map(toDraft));
    opened = [];
  });
  const changed = $derived(JSON.stringify(drafts) !== stored);

  function move(index: number, step: number) {
    const next = [...drafts];
    const [moved] = next.splice(index, 1);
    if (moved !== undefined) {
      next.splice(index + step, 0, moved);
      drafts = next;
      const open = drafts.map((_, other) => opened[other] ?? false);
      const [movedOpen] = open.splice(index, 1);
      open.splice(index + step, 0, movedOpen ?? false);
      opened = open;
    }
  }

  function add() {
    opened = [...drafts.map((_, other) => opened[other] ?? false), true];
    drafts = [...drafts, { id: '', name: '', description: '', blocksMerge: false, postedAs: 'thread', checked: true }];
  }

  function remove(index: number) {
    opened = drafts.map((_, other) => opened[other] ?? false).filter((_, other) => other !== index);
    drafts = drafts.filter((_, other) => other !== index);
  }
</script>

<div class="card group">
  <p class="section-title">{t('levelsTitle')}</p>
  <p class="hint">{t('levelsHint')}</p>
  <ol class="levels">
    {#each drafts as draft, index (index)}
      <li>
        <details
          class="level"
          open={opened[index] ?? false}
          ontoggle={(event) => (opened[index] = event.currentTarget.open)}
        >
        <summary class="head">
          <strong>{levelName({ ...draft, name: draft.name.trim() || null }) || t('levelsNew')}</strong>
          <span class="mono id">{draft.id}</span>
          {#if draft.blocksMerge}<span class="pill warn">{t('levelsBlocksMerge')}</span>{/if}
          {#if draft.checked}<span class="pill">{t('levelsChecked')}</span>{/if}
          <span class="moves">
            <button type="button" class="ghost" disabled={index === 0} onclick={() => move(index, -1)}>
              ↑ {t('levelsMoveUp')}
            </button>
            <button type="button" class="ghost" disabled={index === drafts.length - 1} onclick={() => move(index, 1)}>
              ↓ {t('levelsMoveDown')}
            </button>
            <button type="button" class="ghost" onclick={() => remove(index)}>{t('levelsRemove')}</button>
          </span>
        </summary>
        <div class="body">
        <div class="pair">
          <label class="field">
            <span>{t('levelsName')}</span>
            <input type="text" bind:value={draft.name} placeholder={t('levelsNameHint')} />
          </label>
          <label class="field">
            <span>{t('levelsId')}</span>
            <input type="text" bind:value={draft.id} spellcheck="false" />
            <span class="hint">{t('levelsIdHint')}</span>
          </label>
        </div>
        <label class="field">
          <span>{t('levelsDescription')}</span>
          <textarea rows="2" bind:value={draft.description}></textarea>
        </label>
        <div class="flags">
          <label class="check">
            <input type="checkbox" bind:checked={draft.blocksMerge} />
            <span>{t('levelsBlocksMerge')}</span>
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={draft.checked} />
            <span>{t('levelsChecked')}</span>
          </label>
          <label class="check">
            <span>{t('levelsPostedAs')}</span>
            <select bind:value={draft.postedAs}>
              {#each POSTED as option (option.value)}
                <option value={option.value}>{t(option.label)}</option>
              {/each}
            </select>
          </label>
        </div>
        </div>
        </details>
      </li>
    {/each}
  </ol>
  <div class="actions">
    <button type="button" onclick={add}>{t('levelsAdd')}</button>
    <button type="button" class="primary" disabled={!changed} onclick={() => onsave(drafts)}>
      {t('levelsSave')}
    </button>
    <button type="button" class="ghost" disabled={!changed} onclick={() => (drafts = levels.map(toDraft))}>
      {t('levelsUndo')}
    </button>
    <button type="button" class="ghost reset" onclick={onreset}>{t('levelsReset')}</button>
  </div>
</div>

<style>
  .group {
    display: grid;
    gap: 12px;
  }

  .levels {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }

  .level {
    padding: 8px 0;
    border-top: 1px solid var(--border);
  }

  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 8px 0 6px;
  }

  summary {
    cursor: pointer;
    list-style: none;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  summary::before {
    content: '›';
    width: 10px;
    color: var(--muted);
    transition: transform 0.12s;
  }

  .level[open] > summary::before {
    transform: rotate(90deg);
  }

  .id {
    color: var(--muted);
  }

  .head,
  .flags,
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .moves,
  .reset {
    margin-left: auto;
  }

  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-items: start;
    gap: 8px;
  }

  .field {
    display: grid;
    align-content: start;
    gap: 4px;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }

  .check input {
    padding: 0;
  }

  textarea {
    background: var(--bg);
  }
</style>
