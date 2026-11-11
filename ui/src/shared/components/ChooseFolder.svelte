<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t } from '../../lib/i18n';

  type Props = { onpick: (path: string) => void; disabled?: boolean };
  const { onpick, disabled = false }: Props = $props();
  let open = $state(false);

  async function choose() {
    open = true;
    const result = await commands.pickFolder();
    open = false;
    // A cancelled or failed dialog leaves the typed path as it was.
    if (result.status === 'ok' && result.data !== null) {
      onpick(result.data);
    }
  }
</script>

<button type="button" onclick={choose} disabled={disabled || open}>{t('chooseFolder')}</button>
