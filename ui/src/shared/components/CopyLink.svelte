<script lang="ts">
  import { t } from '../../lib/i18n';
  import { tip } from '../actions/tooltip';
  import Icon from './Icon.svelte';

  /** Compact shows only an icon, for rows where space is tight. */
  type Props = { url: string; compact?: boolean };
  const { url, compact = false }: Props = $props();

  const FEEDBACK_MS = 1500;
  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const label = $derived(copied ? t('copied') : t('rowCopyLink'));

  async function copy() {
    await navigator.clipboard.writeText(url);
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), FEEDBACK_MS);
  }

  $effect(() => () => clearTimeout(timer));
</script>

{#if compact}
  <button type="button" class="ghost icon" class:on={copied} use:tip={label} aria-label={label} onclick={copy}>
    <Icon name={copied ? 'check' : 'link'} size={15} />
  </button>
{:else}
  <button type="button" onclick={copy}>{label}</button>
{/if}

<style>
  .icon {
    display: grid;
    place-items: center;
    padding: 6px;
  }

  .icon.on {
    color: var(--accent);
  }
</style>
