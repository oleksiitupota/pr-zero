<script lang="ts">
  import { t } from '../../lib/i18n';
  import { inbox } from '../../lib/stores/inbox.svelte';
  import { tip } from '../../shared/actions/tooltip';

  let open = $state(false);
  let newRepo = $state('');

  const repos = $derived(inbox.inbox?.repos ?? []);
  const listed = $derived(inbox.inbox?.reposListed ?? false);
  const shownCount = $derived(repos.filter((repo) => repo.shown).length);

  async function addRepo(event: SubmitEvent) {
    event.preventDefault();
    if (await inbox.changeRepoList({ kind: 'add', repo: newRepo })) {
      newRepo = '';
    }
  }
</script>

<div class="picker">
  <button type="button" aria-expanded={open} data-stand="repos-toggle" onclick={() => (open = !open)}>
    {t('reposTitle')}
    <span class="pill" class:accent={shownCount < repos.length}>{shownCount} / {repos.length}</span>
    <span aria-hidden="true">{open ? '▴' : '▾'}</span>
  </button>

  {#if open}
    <div class="panel card" role="group" aria-label={t('reposTitle')}>
      <p class="hint">{t('reposPickHint')}</p>
      <ul>
        {#each repos as choice (choice.repo)}
          <li>
            <label>
              <input
                type="checkbox"
                checked={choice.shown}
                onchange={(event) => inbox.setRepoShown(choice.repo, event.currentTarget.checked)}
              />
              <span class="name">{choice.repo}</span>
              <span class="hint">{choice.count}</span>
            </label>
            <button
              type="button"
              class="ghost remove"
              use:tip={t('repoRemoveHint')}
              disabled={inbox.refreshing}
              onclick={() => inbox.changeRepoList({ kind: 'remove', repo: choice.repo })}
            >
              {t('repoRemove')}
            </button>
          </li>
        {:else}
          <li class="hint">{t('reposNone')}</li>
        {/each}
      </ul>

      <form onsubmit={addRepo}>
        <input
          type="text"
          bind:value={newRepo}
          placeholder={t('repoAddPlaceholder')}
          aria-label={t('repoAdd')}
          autocomplete="off"
          spellcheck="false"
        />
        <button type="submit" disabled={inbox.refreshing || newRepo.trim() === ''}>{t('repoAdd')}</button>
      </form>

      <p class="hint">{listed ? t('reposListedHint') : t('reposAllHint')}</p>
      {#if listed}
        <button type="button" disabled={inbox.refreshing} onclick={() => inbox.changeRepoList({ kind: 'clear' })}>
          {t('reposShowAll')}
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .picker {
    position: relative;
    flex: none;
  }

  .picker > button {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .panel {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 10;
    width: 340px;
    display: grid;
    gap: 10px;
    box-shadow: 0 10px 30px rgb(0 0 0 / 18%);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px;
    max-height: 260px;
    overflow-y: auto;
  }

  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  label {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
    padding: 3px 0;
  }

  label input {
    padding: 0;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .remove {
    font-size: 12px;
    padding: 2px 6px;
  }

  form {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 6px;
  }
</style>
