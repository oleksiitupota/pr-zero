<script lang="ts">
  import { commands } from '../../lib/bindings';
  import type { AppError, ModeSettings, Thresholds } from '../../lib/types';
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';

  type Field = { key: keyof Thresholds; label: MessageKey };
  const FIELDS: Field[] = [
    { key: 'quickMaxCoreLines', label: 'modesQuickLines' },
    { key: 'deepMinSecurityMatches', label: 'modesDeepSecurity' },
    { key: 'standardExtraRoles', label: 'modesStandardRoles' },
    { key: 'largePrLines', label: 'modesLargeLines' },
    { key: 'largePrFiles', label: 'modesLargeFiles' },
  ];

  let current = $state<ModeSettings | null>(null);
  let values = $state<Thresholds | null>(null);
  let error = $state<AppError | null>(null);

  function accept(result: Awaited<ReturnType<typeof commands.modeSettings>>) {
    if (result.status === 'ok') {
      current = result.data;
      values = { ...result.data.values };
      error = null;
    } else {
      error = result.error;
    }
  }

  async function save(wanted: Thresholds) {
    accept(await commands.saveModeSettings(wanted));
  }

  function typed(key: keyof Thresholds, raw: string) {
    const number = Number.parseInt(raw, 10);
    if (values && Number.isFinite(number) && number >= 0) {
      void save({ ...values, [key]: number });
    }
  }

  $effect(() => {
    void commands.modeSettings().then(accept);
  });
</script>

<div class="card group">
  <p class="section-title">{t('modesTitle')}</p>
  <p class="hint">{t('modesHint')}</p>
  {#if current && values}
    {#each FIELDS as field (field.key)}
      <label class="threshold">
        <span>{t(field.label)}</span>
        <input
          class="short"
          type="number"
          min="0"
          value={values[field.key]}
          onchange={(event) => typed(field.key, event.currentTarget.value)}
        />
        <span class="hint">{t('modesDefault')} {current.defaults[field.key]}</span>
      </label>
    {/each}
    {#if current.unusedLines.length > 0}
      <p class="hint warn" role="status">{t('modesUnused')} {current.unusedLines.join('; ')}</p>
    {/if}
    <div>
      <button type="button" class="ghost" onclick={() => current && save(current.defaults)}>
        {t('modesReset')}
      </button>
    </div>
  {/if}
  {#if error}
    <ErrorNotice {error} />
  {/if}
</div>

<style>
  /* The usual value sits under the label, so every number field lines up. */
  .threshold {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 96px;
    column-gap: 12px;
    align-items: center;
    padding: 4px 0;
  }

  .threshold input {
    grid-column: 2;
    grid-row: 1 / span 2;
    width: 100%;
    box-sizing: border-box;
  }

  .threshold .hint {
    grid-column: 1;
  }

  .warn {
    color: var(--warn);
  }
</style>
