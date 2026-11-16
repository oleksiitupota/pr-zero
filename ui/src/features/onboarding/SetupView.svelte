<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t, tn } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { errorKey } from '../../lib/i18n/labels';
  import type { AppError, EnvironmentReport, ToolStatus } from '../../lib/types';
  import ChooseFolder from '../../shared/components/ChooseFolder.svelte';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';

  type Props = { onback: () => void };
  const { onback }: Props = $props();
  type ToolRow = { name: string; status: ToolStatus; hint: MessageKey };

  let report = $state<EnvironmentReport | null>(null);
  let error = $state<AppError | null>(null);
  let checking = $state(false);
  let clonesRoot = $state('');
  let knownClones = $state<number | null>(null);
  let finding = $state(false);

  $effect(() => {
    void commands.getSettings().then((result) => {
      if (result.status === 'ok') {
        clonesRoot = result.data.clonesRoot ?? '';
        knownClones = Object.keys(result.data.clones).length;
      }
    });
  });

  async function findClones() {
    finding = true;
    const result = await commands.discoverClones(clonesRoot);
    finding = false;
    if (result.status === 'ok') {
      knownClones = Object.keys(result.data.clones).length;
      error = null;
    } else {
      error = result.error;
    }
  }

  const tools = $derived<ToolRow[]>(
    report
      ? [
          { name: 'git', status: report.git, hint: 'setupGitHint' },
          { name: 'gh', status: report.gh, hint: 'setupGhHint' },
          { name: 'claude', status: report.claude, hint: 'setupClaudeHint' },
        ]
      : [],
  );

  async function check() {
    checking = true;
    const result = await commands.checkEnvironment();
    checking = false;
    if (result.status === 'ok') {
      report = result.data;
      error = null;
    } else {
      error = result.error;
    }
  }

  $effect(() => {
    void check();
  });

  async function testTerminal() {
    const result = await commands.testTerminal();
    error = result.status === 'error' ? result.error : null;
  }

  async function setAutostart(enabled: boolean) {
    const result = await commands.setAutostart(enabled);
    if (result.status === 'error') {
      error = result.error;
    } else if (report) {
      report.autostart = result.data;
    }
  }
</script>

<section>
  <div>
    <h1 class="page-title">{t('setupTitle')}</h1>
    <p class="hint">{t('setupIntro')}</p>
  </div>

  {#if report}
    <ul>
      {#each tools as tool (tool.name)}
        <li>
          <span class="mark" class:ok={tool.status.found}>{tool.status.found ? '✓' : '✕'}</span>
          <span class="name">{tool.name}</span>
          {#if tool.status.found}
            <span class="hint">{tool.status.version ?? t('setupFound')} · {tool.status.path}</span>
          {:else}
            <span class="hint">{t('setupMissing')} · {t(tool.hint)}</span>
          {/if}
        </li>
      {/each}
      <li>
        <span class="mark" class:ok={report.account !== null}>{report.account ? '✓' : '✕'}</span>
        <span class="name">{t('setupAccount')}</span>
        <span class="hint">
          {report.account ?? (report.accountProblem ? t(errorKey[report.accountProblem]) : t('setupAccountMissing'))}
        </span>
      </li>
    </ul>

    <p class="status" class:ok={report.ready}>{report.ready ? t('setupReady') : t('setupNotReady')}</p>

    <div class="block card">
      <p class="name">{t('setupTerminal')}</p>
      <p class="hint">{t('setupTerminalHint')}</p>
      <button type="button" onclick={testTerminal} disabled={!report.claude.found}>{t('setupTerminalTest')}</button>
    </div>

    <div class="block card">
      <p class="name">{t('setupClones')}</p>
      <p class="hint">{t('setupClonesHint')}</p>
      <div class="find">
        <input type="text" bind:value={clonesRoot} spellcheck="false" aria-label={t('settingsClonesRoot')} />
        <ChooseFolder onpick={(path) => (clonesRoot = path)} disabled={finding} />
        <button type="button" onclick={findClones} disabled={finding || clonesRoot.trim() === ''}>
          {finding ? t('settingsFinding') : t('settingsFindClones')}
        </button>
      </div>
      {#if knownClones !== null}<p class="hint">{tn('setupClonesFound', knownClones)}</p>{/if}
    </div>

    <label class="check">
      <input
        type="checkbox"
        checked={report.autostart}
        onchange={(event) => setAutostart(event.currentTarget.checked)}
      />
      <span>{t('setupAutostart')}</span>
    </label>
  {/if}

  {#if error}
    <ErrorNotice {error} />
  {/if}

  <div class="actions">
    <button type="button" onclick={check} disabled={checking}>{checking ? t('setupChecking') : t('setupCheckAgain')}</button>
    <button type="button" class="primary" onclick={onback}>{t('setupContinue')}</button>
  </div>
</section>

<style>
  .find {
    display: grid;
    grid-template-columns: 1fr;
    grid-auto-flow: column;
    grid-auto-columns: auto;
    gap: 8px;
  }

  section {
    display: grid;
    gap: 14px;
    max-width: 720px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }

  li {
    display: grid;
    grid-template-columns: 18px 130px 1fr;
    gap: 8px;
    align-items: baseline;
  }

  .mark {
    color: var(--danger);
    font-weight: 700;
  }

  .mark.ok,
  .status.ok {
    color: var(--ok);
  }

  .name {
    margin: 0;
    font-weight: 600;
  }

  .status {
    margin: 0;
    color: var(--warn);
  }

  .block {
    display: grid;
    gap: 6px;
    justify-items: start;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }

  .actions {
    display: flex;
    gap: 8px;
  }
</style>
