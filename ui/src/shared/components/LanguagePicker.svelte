<script lang="ts">
  import { commands } from '../../lib/bindings';
  import type { ReviewLanguage } from '../../lib/types';
  import { t } from '../../lib/i18n';

  /** The value is the language's English name, as the agent is told it. */
  type Props = {
    value: string;
    onchange?: (value: string) => void;
    id?: string;
    /** When given, an empty value can be chosen and is shown under this label. */
    emptyLabel?: string;
  };
  let { value = $bindable(), onchange, id, emptyLabel }: Props = $props();

  const OTHER = 'other:';
  let languages = $state<ReviewLanguage[]>([]);
  let wantsOther = $state(false);
  const listed = $derived(
    (emptyLabel !== undefined && value === '') || languages.some((language) => language.name === value),
  );
  const other = $derived(wantsOther || (languages.length > 0 && !listed));
  const selected = $derived(other ? OTHER : value);

  $effect(() => {
    void commands.reviewLanguages().then((list) => (languages = list));
  });

  function choose(next: string) {
    wantsOther = next === OTHER;
    // Another language is saved once its name is typed; the previous one stays until then.
    if (!wantsOther) {
      value = next;
      onchange?.(next);
    }
  }

  function typed() {
    if (value.trim() !== '') {
      onchange?.(value.trim());
    }
  }
</script>

<span class="picker">
  <select {id} value={selected} onchange={(event) => choose(event.currentTarget.value)}>
    {#if emptyLabel !== undefined}
      <option value="">{emptyLabel}</option>
    {/if}
    {#each languages as language (language.name)}
      <option value={language.name}>{language.native}</option>
    {/each}
    <option value={OTHER}>{t('settingsLanguageOther')}</option>
  </select>
  {#if other}
    <input
      type="text"
      bind:value
      onchange={typed}
      placeholder={t('settingsLanguageOtherPlaceholder')}
      aria-label={t('settingsLanguageOther')}
    />
  {/if}
</span>

<style>
  .picker {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
</style>
