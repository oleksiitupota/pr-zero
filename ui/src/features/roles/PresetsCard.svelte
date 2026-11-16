<script lang="ts">
  import { commands } from '../../lib/bindings';
  import type { Effort, ReviewPreset, RoleInfo } from '../../lib/types';
  import { t } from '../../lib/i18n';
  import EffortPicker from '../../shared/components/EffortPicker.svelte';
  import ModelPicker from '../../shared/components/ModelPicker.svelte';

  type Props = { presets: ReviewPreset[]; onsave: (presets: ReviewPreset[]) => void };
  let { presets, onsave }: Props = $props();

  /** The position being edited; the length of the list means a new preset. */
  let editing = $state<number | null>(null);
  let name = $state('');
  let roleIds = $state<string[]>([]);
  let model = $state('');
  let effort = $state<Effort>('auto');
  let instructions = $state('');
  let sequential = $state(false);
  let roles = $state<RoleInfo[]>([]);

  $effect(() => {
    void commands.listRoles().then((result) => {
      roles = result.status === 'ok' ? result.data.roles : [];
    });
  });

  function open(index: number) {
    const preset = presets[index];
    editing = index;
    name = preset?.name ?? '';
    roleIds = preset ? [...preset.roleIds] : [];
    model = preset?.model ?? '';
    effort = preset?.effort ?? 'auto';
    instructions = preset?.instructions ?? '';
    sequential = preset?.sequential ?? false;
  }

  function save() {
    if (editing === null) {
      return;
    }
    const edited: ReviewPreset = { name, roleIds, model: model.trim() || null, effort, instructions, sequential };
    const next = [...presets];
    next[editing] = edited;
    onsave(next);
    editing = null;
  }

  /** Swaps a step with the one before it. */
  function moveUp(index: number) {
    const next = [...roleIds];
    const [moved] = next.splice(index, 1);
    if (moved !== undefined) {
      next.splice(index - 1, 0, moved);
      roleIds = next;
    }
  }

  function titleOf(id: string): string {
    return roles.find((role) => role.id === id)?.title ?? id;
  }

  function remove() {
    onsave(presets.filter((_, index) => index !== editing));
    editing = null;
  }
</script>

<div class="card group">
  <p class="section-title">{t('presetsTitle')}</p>
  {#if editing === null}
    <p class="hint">{t('presetsHint')}</p>
    {#each presets as preset, index (preset.name)}
      <div class="preset">
        <span class="about">
          <strong>{preset.name}</strong>
          <span class="hint">{preset.roleIds.join(preset.sequential ? ' → ' : ', ')}</span>
        </span>
        <button type="button" class="ghost" onclick={() => open(index)}>{t('rolesEdit')}</button>
      </div>
    {:else}
      <p class="hint">{t('presetsNone')}</p>
    {/each}
    <div>
      <button type="button" onclick={() => open(presets.length)}>{t('presetsNew')}</button>
    </div>
  {:else}
    <label class="field">
      <span>{t('presetsName')}</span>
      <input class="medium" type="text" bind:value={name} />
    </label>
    <fieldset class="field">
      <legend>{t('rolesLabel')}</legend>
      {#each roles as role (role.id)}
        <label class="check">
          <input type="checkbox" value={role.id} bind:group={roleIds} />
          <span>{role.title}</span>
        </label>
      {/each}
    </fieldset>
    <label class="check">
      <input type="checkbox" bind:checked={sequential} />
      <span>{t('presetsSequential')}</span>
    </label>
    {#if sequential}
      <div class="field">
        <span>{t('presetsOrder')}</span>
        <ol class="steps">
          {#each roleIds as id, index (id)}
            <li>
              <span>{titleOf(id)}</span>
              {#if index > 0}
                <button type="button" class="ghost" onclick={() => moveUp(index)}>↑ {t('presetsMoveUp')}</button>
              {/if}
            </li>
          {/each}
        </ol>
        <span class="hint">{t('presetsSequentialHint')}</span>
      </div>
    {/if}
    <div class="field">
      <label for="preset-model">{t('modelLabel')}</label>
      <ModelPicker id="preset-model" bind:value={model} />
    </div>
    <div class="field">
      <label for="preset-effort">{t('effortLabel')}</label>
      <EffortPicker id="preset-effort" bind:value={effort} />
    </div>
    <label class="field">
      <span>{t('presetsInstructions')}</span>
      <textarea rows="3" bind:value={instructions}></textarea>
      <span class="hint">{t('presetsInstructionsHint')}</span>
    </label>
    <div class="actions">
      <button type="button" class="primary" onclick={save} disabled={name.trim() === '' || roleIds.length === 0}>
        {t('rolesSave')}
      </button>
      <button type="button" class="ghost" onclick={() => (editing = null)}>{t('rolesCancel')}</button>
      {#if editing < presets.length}
        <button type="button" class="ghost danger" onclick={remove}>{t('rolesDelete')}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .preset {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 0;
    border-top: 1px solid var(--border);
  }

  .about {
    display: grid;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
  }

  .steps {
    margin: 0;
    padding-left: 20px;
    display: grid;
    gap: 4px;
  }

  .steps li > span {
    margin-right: 8px;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  .danger {
    margin-left: auto;
  }
</style>
