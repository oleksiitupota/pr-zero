<script lang="ts">
  import { commands } from '../../lib/bindings';
  import type { Effort } from '../../lib/types';
  import { t } from '../../lib/i18n';
  import { effortKey } from '../../lib/i18n/labels';

  type Props = { value: Effort; onchange?: (value: Effort) => void; id?: string };
  let { value = $bindable(), onchange, id }: Props = $props();

  let levels = $state<Effort[]>([]);

  $effect(() => {
    void commands.effortLevels().then((list) => (levels = list));
  });

  function choose(index: number) {
    const next = levels[index];
    if (next !== undefined) {
      value = next;
      onchange?.(next);
    }
  }
</script>

<select {id} value={levels.indexOf(value)} onchange={(event) => choose(Number(event.currentTarget.value))}>
  {#each levels as level, index (level)}
    <option value={index}>{t(effortKey[level])}</option>
  {/each}
</select>
