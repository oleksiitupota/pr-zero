<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t } from '../../lib/i18n';
  import type { EditorChoice } from '../../lib/types';

  /** An empty value means the first editor found on this machine. */
  type Props = { value: string; onchange?: (value: string) => void; id?: string };
  let { value = $bindable(), onchange, id }: Props = $props();

  const CUSTOM = 'custom:';
  let editors = $state<EditorChoice[]>([]);
  let loaded = $state(false);
  let wantsCustom = $state(false);
  const listed = $derived(editors.some((editor) => editor.command === value));
  const custom = $derived(wantsCustom || (value !== '' && loaded && !listed));
  const selected = $derived(custom ? CUSTOM : value);

  $effect(() => {
    void commands.installedEditors().then((result) => {
      editors = result.status === 'ok' ? result.data : [];
      loaded = true;
    });
  });

  function choose(next: string) {
    wantsCustom = next === CUSTOM;
    // A custom command is sent once it is typed; switching to it alone changes nothing yet.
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
    <option value="">{t('editorAuto')}</option>
    {#each editors as editor (editor.command)}
      <option value={editor.command}>{editor.name}</option>
    {/each}
    <option value={CUSTOM}>{t('editorCustom')}</option>
  </select>
  {#if custom}
    <input
      type="text"
      bind:value
      onchange={typed}
      placeholder={t('editorCustomPlaceholder')}
      spellcheck="false"
      aria-label={t('editorCustom')}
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

  input {
    flex: 1;
    min-width: 200px;
  }
</style>
