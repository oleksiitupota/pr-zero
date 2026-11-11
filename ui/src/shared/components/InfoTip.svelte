<script lang="ts">
  import { t } from '../../lib/i18n';
  import { tip } from '../actions/tooltip';

  type Props = { text: string };
  const { text }: Props = $props();
</script>

<!-- A small question mark next to a label: hover, focus or click shows the explanation. -->
<button type="button" class="info" data-tip-sticky use:tip={text} aria-label={t('moreInfo')}>?</button>

<style>
  .info {
    display: inline-grid;
    place-items: center;
    width: 16px;
    height: 16px;
    padding: 0;
    border-radius: 50%;
    border: 1px solid var(--border-strong);
    background: none;
    color: var(--muted);
    font-size: 10.5px;
    font-weight: 700;
    line-height: 1;
    vertical-align: middle;
    text-transform: none;
    letter-spacing: 0;
  }

  .info:hover:not(:disabled) {
    background: none;
    border-color: var(--muted);
    color: var(--fg);
  }
</style>
