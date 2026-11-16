<script lang="ts">
  import { commands } from '../../lib/bindings';
  import type { AppError, RoleDraft, RoleInfo, RoleList } from '../../lib/types';
  import { t } from '../../lib/i18n';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';

  type DraftResult = Awaited<ReturnType<typeof commands.readRole>>;
  type ListResult = Awaited<ReturnType<typeof commands.listRoles>>;

  let list = $state<RoleList | null>(null);
  let draft = $state<RoleDraft | null>(null);
  let text = $state('');
  let confirmingDelete = $state(false);
  let error = $state<AppError | null>(null);

  const edited = $derived(draft ? list?.roles.find((role) => role.id === draft?.id) : undefined);

  function acceptList(result: ListResult): boolean {
    if (result.status === 'ok') {
      list = result.data;
      error = null;
      return true;
    }
    error = result.error;
    return false;
  }

  async function open(request: Promise<DraftResult>) {
    const result = await request;
    if (result.status === 'ok') {
      draft = result.data;
      text = result.data.text;
      confirmingDelete = false;
      error = null;
    } else {
      error = result.error;
    }
  }

  function close() {
    draft = null;
    error = null;
  }

  async function save() {
    if (draft && acceptList(await commands.saveRole(draft.id, text))) {
      close();
    }
  }

  async function remove() {
    if (!confirmingDelete) {
      confirmingDelete = true;
      return;
    }
    if (draft && acceptList(await commands.deleteRole(draft.id))) {
      close();
    }
  }

  async function openFolder() {
    const result = await commands.openRolesFolder();
    error = result.status === 'error' ? result.error : null;
  }

  $effect(() => {
    void commands.listRoles().then(acceptList);
  });
</script>

{#snippet row(role: RoleInfo)}
  <div class="role">
    <div class="about">
      <span class="name">
        <strong>{role.title}</strong>
        {#if role.layer === 'personal'}
          <span class="pill">{t(role.replacesBuiltIn ? 'rolesReplaced' : 'roleLayerPersonal')}</span>
        {/if}
      </span>
      <span class="hint">{role.description}</span>
    </div>
    <button type="button" class="ghost" onclick={() => open(commands.readRole(role.id))}>
      {t(role.layer === 'personal' ? 'rolesEdit' : 'rolesCustomize')}
    </button>
  </div>
{/snippet}

<div class="card group">
  <p class="section-title">{t('rolesTitle')}</p>
  {#if draft}
    <p class="hint">{t(draft.own ? 'rolesEditorHintOwn' : 'rolesEditorHintNew')}</p>
    <textarea
      class="editor mono"
      rows="22"
      bind:value={text}
      spellcheck="false"
      aria-label={t('rolesEditorLabel')}
    ></textarea>
    <div class="actions">
      <button type="button" class="primary" onclick={save}>{t('rolesSave')}</button>
      <button type="button" class="ghost" onclick={close}>{t('rolesCancel')}</button>
      {#if draft.own}
        <button type="button" class="ghost danger" onclick={remove}>
          {#if confirmingDelete}
            {t('rolesDeleteConfirm')}
          {:else}
            {t(edited?.replacesBuiltIn ? 'rolesRestore' : 'rolesDelete')}
          {/if}
        </button>
      {/if}
    </div>
  {:else}
    <p class="hint">{t('rolesHintOwn')}</p>
    {#if list}
      <div class="roles">
        {#each list.roles as role (role.id)}
          {@render row(role)}
        {/each}
      </div>
      {#if list.skippedFiles.length > 0}
        <p class="hint warn" role="status">{t('rolesSkipped')} {list.skippedFiles.join(', ')}</p>
      {/if}
    {/if}
    <div class="actions">
      <button type="button" onclick={() => open(commands.newRole())}>{t('rolesNew')}</button>
      <button type="button" class="ghost" onclick={openFolder}>{t('rolesFolder')}</button>
    </div>
    <p class="hint">{t('rolesFolderHint')}</p>
    <p class="hint">{t('rolesTeamHint')}</p>
  {/if}
  {#if error}
    <ErrorNotice {error} />
  {/if}
</div>

<style>
  .roles {
    display: grid;
  }

  .role {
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

  .name {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .editor {
    width: 100%;
    resize: vertical;
    font-size: 12px;
    line-height: 1.5;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  .danger {
    margin-left: auto;
  }

  .warn {
    color: var(--warn);
  }
</style>
