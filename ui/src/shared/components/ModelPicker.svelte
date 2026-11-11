<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t } from '../../lib/i18n';

  /** An empty value means the agent's own default model. */
  type Props = { value: string; onchange?: (value: string) => void; id?: string };
  let { value = $bindable(), onchange, id }: Props = $props();

  const CUSTOM = 'custom:';
  let aliases = $state<string[]>([]);
  let wantsCustom = $state(false);
  const custom = $derived(wantsCustom || (value !== '' && aliases.length > 0 && !aliases.includes(value)));
  const selected = $derived(custom ? CUSTOM : value);

  $effect(() => {
    void commands.modelAliases().then((list) => (aliases = list));
  });

  function choose(next: string) {
    wantsCustom = next === CUSTOM;
    // A custom name is sent once it is typed; switching to it alone changes nothing yet.
    value = wantsCustom ? '' : next;
    if (!wantsCustom) {
      onchange?.(next);
    }
  }

  function typed() {
    onchange?.(value.trim());
  }
</script>

<span class="picker">
  <select {id} value={selected} onchange={(event) => choose(event.currentTarget.value)}>
    <option value="">{t('modelDefault')}</option>
    {#each aliases as alias (alias)}
      <option value={alias}>{alias}</option>
    {/each}
    <option value={CUSTOM}>{t('modelCustom')}</option>
  </select>
  {#if custom}
    <input
      type="text"
      bind:value
      onchange={typed}
      placeholder={t('modelCustomPlaceholder')}
      spellcheck="false"
      aria-label={t('modelCustom')}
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
