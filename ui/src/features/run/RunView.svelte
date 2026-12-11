<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { formatElapsed, formatTime, shortSha } from '../../lib/format';
  import { t, tn, tv } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { invalidKey, previousKey, rejectKey } from '../../lib/i18n/labels';
  import { inbox } from '../../lib/stores/inbox.svelte';
  import { runs } from '../../lib/stores/runs.svelte';
  import type { AppError, ComposeChange, ReviewView, RunId, RunStatus } from '../../lib/types';
  import CopyLink from '../../shared/components/CopyLink.svelte';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import SafeMarkdown from '../../shared/components/SafeMarkdown.svelte';
  import ComposePanel from '../compose-review/ComposePanel.svelte';
  import FindingsList from '../compose-review/FindingsList.svelte';
  import PostBar from '../compose-review/PostBar.svelte';
  import { tip } from '../../shared/actions/tooltip';
  import InfoTip from '../../shared/components/InfoTip.svelte';

  type Props = {
    runId: RunId;
    onback: () => void;
    onreview: (url: string) => void;
    onopen: (runId: RunId) => void;
  };
  const { runId, onback, onreview, onopen }: Props = $props();

  const CLOCK_TICK_MS = 30_000;
  type Step = { label: MessageKey; hint: MessageKey };
  const STEPS: Step[] = [
    { label: 'stepPrepare', hint: 'stepPrepareHint' },
    { label: 'stepClaude', hint: 'stepClaudeHint' },
    { label: 'stepYou', hint: 'stepYouHint' },
    { label: 'stepPosted', hint: 'stepPostedHint' },
  ];
  /** The step a review is at; a cancelled one is at none. */
  const stepOf: Record<RunStatus, number> = {
    preparing: 0,
    running: 1,
    invalid: 1,
    ready: 2,
    posted: 4,
    abandoned: -1,
  };
  const headline: Record<RunStatus, MessageKey> = {
    preparing: 'headPreparing',
    running: 'headRunning',
    invalid: 'headInvalid',
    ready: 'headReady',
    posted: 'headPosted',
    abandoned: 'headAbandoned',
  };
  const advice: Record<RunStatus, MessageKey> = {
    preparing: 'advicePreparing',
    running: 'runningHint',
    invalid: 'adviceInvalid',
    ready: 'adviceReady',
    posted: 'advicePosted',
    abandoned: 'adviceAbandoned',
  };

  let view = $state<ReviewView | null>(null);
  let error = $state<AppError | null>(null);
  let editorError = $state<AppError | null>(null);
  let copied = $state(false);
  let posting = $state(false);
  let restarting = $state(false);
  let now = $state(Date.now());

  async function load() {
    const result = await commands.loadReview(runId);
    if (result.status === 'ok') {
      view = result.data;
      error = null;
    } else {
      error = result.error;
    }
  }

  // One question to the host per opened review; publishing asks again anyway.
  let driftChecked = false;
  $effect(() => {
    if (view?.canPost && !driftChecked) {
      driftChecked = true;
      void commands.checkDrift(runId).then((result) => {
        if (result.status === 'ok') {
          view = result.data;
        }
      });
    }
  });

  // Reload when the run changes in the background.
  $effect(() => {
    void runs.revision;
    void load();
  });

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), CLOCK_TICK_MS);
    return () => clearInterval(timer);
  });

  async function markFailed() {
    const result = await commands.abandonRun(runId);
    if (result.status === 'error') {
      error = result.error;
    }
    await Promise.all([load(), runs.refresh()]);
  }

  // Same mode and roles again; the terminal opens for the new run.
  async function restartRun() {
    restarting = true;
    const result = await commands.restartRun(runId);
    restarting = false;
    void runs.refresh();
    if (result.status === 'ok') {
      onopen(result.data.id);
      return;
    }
    error = result.error;
    if (result.error.kind === 'prepareFailed' && result.error.runId) {
      onopen(result.error.runId);
    }
  }

  async function change(update: ComposeChange) {
    const result = await commands.updateCompose(runId, update);
    if (result.status === 'ok') {
      view = result.data;
      error = null;
      return;
    }
    // The refusal means the screen is behind the agent's output: show the current one.
    if (result.error.kind === 'outputChanged') {
      await load();
    }
    error = result.error;
  }

  // Runs only from the click on the post button.
  async function post() {
    if (!view) {
      return;
    }
    posting = true;
    const result = await commands.postReview(runId, view.drift);
    posting = false;
    if (result.status === 'ok') {
      view = result.data;
      error = null;
      void runs.refresh();
      return;
    }
    // The refused attempt has already learned what changed: show it.
    if (result.error.kind === 'prChanged' || result.error.kind === 'outputChanged') {
      await load();
    }
    error = result.error;
  }

  // Gives this run up and opens the start dialog for the same pull request.
  async function restart() {
    if (!view) {
      return;
    }
    const url = prUrl;
    const result = await commands.abandonRun(runId);
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    void runs.refresh();
    onreview(url);
  }

  const prUrl = $derived(
    view ? `https://github.com/${view.run.pr.owner}/${view.run.pr.repo}/pull/${view.run.pr.number}` : '',
  );
  let postBar = $state<PostBar | null>(null);
  // Offered, never started: the next review begins with my click on the usual dialog.
  const queueNext = $derived(inbox.inbox?.queueNext ?? null);

  function openOnGitHub(url: string) {
    void commands.openInBrowser(url);
  }

  async function openInEditor() {
    const result = await commands.openInEditor(runId);
    editorError = result.status === 'error' ? result.error : null;
  }

  async function copyRepairMessage(message: string) {
    await navigator.clipboard.writeText(message);
    copied = true;
  }
</script>

<section>
  <button type="button" class="ghost back" onclick={onback}>← {t('backToReviews')}</button>

  {#if view}
    {@const run = view.run}
    {@const step = stepOf[run.status]}
    <header>
      <div class="heading">
        <h1 class="page-title">{run.title}</h1>
        <p class="hint">
          <span>{run.pr.owner}/{run.pr.repo} #{run.pr.number}</span> ·
          <span>{t('reviewedCommit')} <code>{shortSha(run.headSha)}</code></span> ·
          <span>{t('startedAt')} {formatTime(run.startedAt)}</span>
        </p>
      </div>
      <div class="links">
        <button type="button" onclick={openInEditor} use:tip={t('openInEditorHint')}>{t('openInEditor')}</button>
        <CopyLink url={prUrl} />
        <button type="button" onclick={() => openOnGitHub(prUrl)}>{t('rowOpen')}</button>
      </div>
    </header>
    {#if editorError}
      <ErrorNotice error={editorError} />
    {/if}

    <ol class="steps" aria-label={t('stepsLabel')}>
      {#each STEPS as item, index (item.label)}
        <li
          class:done={step > index}
          class:current={step === index}
          aria-current={step === index ? 'step' : undefined}
          use:tip={t(item.hint)}
        >
          <span class="dot">{step > index ? '✓' : index + 1}</span>
          <span>{t(item.label)}</span>
        </li>
      {/each}
    </ol>

    {#if queueNext && !view.active}
      {@const next = queueNext}
      <div class="card queue">
        <span class="pill accent" use:tip={t('queueHint')}>{tv('queueWaiting', String(next.waiting))}</span>
        <span class="next">{t('queueNext')}: <strong>{next.title}</strong></span>
        <button type="button" class="soft" data-stand="queue-next" onclick={() => onreview(next.url)}>
          {t('rowReview')}
        </button>
      </div>
    {/if}

    <div class="card now" class:attention={run.status === 'invalid'}>
      <div class="now-text">
        <p class="now-title">
          {t(headline[run.status])}
          {#if run.status === 'running'}<span class="pill accent">{formatElapsed(run.startedAt, now)}</span>{/if}
        </p>
        <p class="hint">{t(advice[run.status])}</p>
        {#if run.status === 'running'}
          {@const progress = view.progress}
          <div class="progress" use:tip={t('progressHint')}>
            <div
              class="bar"
              role="progressbar"
              aria-label={t('progressLabel')}
              aria-valuemin="0"
              aria-valuemax={progress?.rolesTotal ?? run.roleIds.length}
              aria-valuenow={progress?.rolesDone ?? 0}
            >
              <span
                class="fill"
                class:unknown={!progress}
                style:width={progress && progress.rolesTotal > 0
                  ? `${(100 * progress.rolesDone) / progress.rolesTotal}%`
                  : undefined}
              ></span>
            </div>
            <p class="hint">
              {#if progress}
                {tn('progressRoles', progress.rolesTotal, `${progress.rolesDone} / ${progress.rolesTotal}`)} ·
                {tn('progressFindings', progress.findings)}
              {:else}
                {t('progressUnknown')}
              {/if}
            </p>
          </div>
        {/if}
        {#if run.error}<pre>{run.error}</pre>{/if}
        {#if view.invalid.length > 0}
          <ul class="reasons">
            {#each view.invalid as reason (reason)}<li>{t(invalidKey[reason])}</li>{/each}
          </ul>
        {/if}
      </div>
      <div class="actions">
        {#if view.repairMessage}
          {@const message = view.repairMessage}
          <button type="button" class="primary" onclick={() => copyRepairMessage(message)}>
            {copied ? t('copied') : t('copyRepairMessage')}
          </button>
        {/if}
        {#if run.postedUrl}
          {@const posted = run.postedUrl}
          <button type="button" class="primary" onclick={() => openOnGitHub(posted)}>{t('postedOpen')}</button>
        {/if}
        {#if run.status === 'running' || run.status === 'invalid' || run.status === 'abandoned'}
          <button type="button" onclick={restartRun} disabled={restarting} use:tip={t('restartHint')}>
            {restarting ? t('restarting') : t('restartRun')}
          </button>
        {/if}
        {#if view.active}
          <button type="button" class="ghost danger" onclick={markFailed} use:tip={t('markFailedHint')}>
            {t('markFailed')}
          </button>
        {/if}
      </div>
    </div>

    {#if view.finished && view.invalid.length === 0}
      {#if view.canPost}
        <ComposePanel {view} {posting} onchange={change} onrestart={restart} />
      {:else}
        <div class="card block">
          <p class="section-title">{t('summaryTitle')}</p>
          <SafeMarkdown source={view.summary} />
        </div>
      {/if}

      {#if view.previous.length > 0}
        <div class="block">
          <p class="section-title">{t('previousTitle')} · {view.previous.length} <InfoTip text={t('previousHint')} /></p>
          <ul class="previous">
            {#each view.previous as item (item.thread.id)}
              <li class="card">
                <p class="previous-top">
                  <span
                    class="pill"
                    class:ok={item.status === 'fixed'}
                    class:warn={item.status === 'not_fixed'}
                  >
                    {item.status ? t(previousKey[item.status]) : t('previousNotJudged')}
                  </span>
                  <span class="mono">{item.thread.path}{item.thread.line ? `:${item.thread.line}` : ''}</span>
                  {#if item.thread.resolved}<span class="hint">{t('previousResolved')}</span>{/if}
                </p>
                {#if item.note}<p>{item.note}</p>{/if}
                <div class="quote"><SafeMarkdown source={item.thread.body} /></div>
              </li>
            {/each}
          </ul>
        </div>
      {/if}

      <FindingsList
        findings={view.findings}
        levels={view.levels}
        editable={view.canPost}
        acceptedCount={view.acceptedCount}
        onchange={change}
        onpreview={() => postBar?.preview()}
      />

      {#if view.rejected.length > 0}
        <details class="card">
          <summary>{t('rejectedTitle')} · {view.rejected.length}</summary>
          <p class="hint">{t('rejectedHint')}</p>
          <ul>
            {#each view.rejected as rejected, index (index)}
              <li>
                <span class="mono">{rejected.file ?? ''}</span>
                {rejected.title ?? t('untitled')} —
                {t(rejectKey[rejected.reason.kind])}{'field' in rejected.reason
                  ? `: ${rejected.reason.field}`
                  : ''}
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    {/if}
  {/if}

  {#if error}
    <ErrorNotice {error} />
  {/if}

  {#if view?.canPost && view.finished && view.invalid.length === 0}
    <PostBar bind:this={postBar} {runId} {view} {posting} onchange={change} onpost={post} />
  {/if}
</section>

<style>
  /* A zero-minimum column: wide content scrolls in its own box, never the page. */
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
    max-width: 1280px;
  }

  .links {
    flex: none;
    display: flex;
    gap: 8px;
  }

  .back {
    justify-self: start;
    padding: 2px 6px;
  }

  /* When the title and the buttons don't both fit, the buttons move under the title. */
  header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }

  .heading {
    flex: 1 1 480px;
    min-width: 0;
    display: grid;
    gap: 2px;
  }

  .heading .hint > span {
    white-space: nowrap;
  }

  code,
  pre {
    font-family: var(--mono);
    font-size: 12px;
  }

  pre {
    margin: 6px 0 0;
    padding: 8px;
    border-radius: 6px;
    background: var(--code-bg);
    white-space: pre-wrap;
    word-break: break-word;
  }

  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 13px;
  }

  /* A thin connector between steps keeps them reading as one sequence. */
  .steps li + li::before {
    content: '';
    width: 28px;
    height: 1px;
    background: var(--border-strong);
  }

  .steps .done + li::before {
    background: var(--ok);
  }

  .steps .dot {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 11px;
    font-weight: 700;
    border: 1px solid var(--border-strong);
  }

  .steps .done {
    color: var(--fg);
  }

  .steps .done .dot {
    border-color: transparent;
    background: var(--ok-bg);
    color: var(--ok);
  }

  .steps .current {
    color: var(--fg);
    font-weight: 600;
  }

  .steps .current .dot {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-fg);
    box-shadow: 0 0 0 3px var(--accent-bg);
  }

  .now {
    border-left: 3px solid var(--accent);
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }

  .now.attention {
    border-color: var(--warn);
    background: var(--warn-bg);
  }

  .now-text {
    display: grid;
    gap: 4px;
    min-width: 0;
  }

  .now-title {
    font-weight: 650;
    font-size: 15px;
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .progress {
    display: grid;
    gap: 6px;
    margin-top: 6px;
    max-width: 420px;
  }

  .bar {
    height: 6px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    width: 0;
    background: var(--accent);
    border-radius: inherit;
    transition: width 400ms ease-out;
  }

  /* Nothing reported yet: a slow sweep says "working" without claiming how far. */
  .fill.unknown {
    width: 30%;
    animation: sweep 1.6s ease-in-out infinite;
  }

  @keyframes sweep {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }

  .reasons {
    margin: 4px 0 0;
    padding-left: 18px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: flex-end;
    flex: none;
  }

  .block {
    display: grid;
    gap: 8px;
  }

  .previous {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }

  .previous li {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
    overflow-wrap: anywhere;
  }

  .previous-top {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }

  .quote {
    border-left: 3px solid var(--border);
    padding-left: 10px;
    color: var(--muted);
  }

  details ul {
    margin: 6px 0 0;
    padding-left: 18px;
    overflow-wrap: anywhere;
  }

  summary {
    cursor: pointer;
    font-weight: 600;
  }

  .queue {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 10px 16px;
  }

  .queue .next {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .queue button {
    flex: none;
  }
</style>
