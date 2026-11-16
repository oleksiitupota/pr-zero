<script lang="ts">
  import { t, tn } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { verdictKey } from '../../lib/i18n/labels';
  import { commands } from '../../lib/bindings';
  import type { AppError, ComposeChange, Drift, OutgoingReview, ReviewView, RunId, Verdict } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import SafeMarkdown from '../../shared/components/SafeMarkdown.svelte';
  import { tip } from '../../shared/actions/tooltip';

  type Props = {
    runId: RunId;
    view: ReviewView;
    posting: boolean;
    onchange: (change: ComposeChange) => void;
    onpost: () => void;
  };
  const { runId, view, posting, onchange, onpost }: Props = $props();

  const postKey: Record<Drift['kind'], MessageKey> = {
    current: 'postReview',
    commitsAdded: 'postOnReviewedCommit',
    rewritten: 'postAsOneComment',
  };

  const verdictHint: Record<Verdict, MessageKey> = {
    APPROVE: 'verdictApproveHint',
    COMMENT: 'verdictCommentHint',
    REQUEST_CHANGES: 'verdictRequestChangesHint',
  };

  let dialog = $state<HTMLDialogElement | null>(null);
  let outgoing = $state<OutgoingReview | null>(null);
  let previewError = $state<AppError | null>(null);
  let loading = $state(false);

  /** Opens the preview of exactly what will be published; publishing happens only from there. */
  export async function preview() {
    if (posting || view.outputChanged || loading) {
      return;
    }
    loading = true;
    outgoing = null;
    previewError = null;
    dialog?.showModal();
    const result = await commands.previewReview(runId, view.drift);
    loading = false;
    if (result.status === 'ok') {
      outgoing = result.data;
    } else {
      previewError = result.error;
    }
  }

  function publish() {
    dialog?.close();
    onpost();
  }

  function onkey(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key === 'Enter' && outgoing) {
      event.preventDefault();
      event.stopPropagation();
      publish();
    }
  }

  function choose(verdict: Verdict) {
    onchange({ kind: 'chooseVerdict', verdict });
  }
</script>

<div class="bar card">
  <fieldset>
    <legend class="hint">{t('verdictTitle')}</legend>
    {#each view.allowedVerdicts as verdict (verdict)}
      <label
        class="option"
        class:chosen={view.verdict === verdict}
        use:tip={view.suggestedVerdict === verdict
          ? `${t(verdictHint[verdict])}. ${t('verdictSuggestedHint')}`
          : t(verdictHint[verdict])}
      >
        <input type="radio" name="verdict" checked={view.verdict === verdict} onchange={() => choose(verdict)} />
        <span>{t(verdictKey[verdict])}</span>
        {#if view.suggestedVerdict === verdict}<span class="hint">({t('verdictSuggested')})</span>{/if}
      </label>
    {/each}
  </fieldset>
  <div class="post">
    <span class="hint">
      {#if view.approveUnchecked}{t('approveReminder')}{:else}{tn('acceptedCount', view.acceptedCount)} · {t('postHint')}{/if}
    </span>
    <button
      type="button"
      class="primary"
      disabled={posting || view.outputChanged}
      use:tip={t('postReviewHint')}
      onclick={preview}
    >
      {posting ? t('posting') : t(postKey[view.drift.kind])}
    </button>
  </div>
</div>

<dialog bind:this={dialog} onkeydown={onkey} aria-labelledby="preview-title">
  <header>
    <h2 id="preview-title">{t('previewTitle')}</h2>
    <p class="hint">{t('previewHint')}</p>
  </header>
  <div class="content">
    {#if loading}
      <p class="hint">{t('previewLoading')}</p>
    {:else if previewError}
      <ErrorNotice error={previewError} />
    {:else if outgoing}
      <p>
        <span class="pill accent">{t(verdictKey[outgoing.verdict])}</span>
        <span class="hint">{t('previewOnCommit')} <code>{outgoing.commit.slice(0, 7)}</code></span>
      </p>
      <div class="part">
        <p class="section-title">{t('summaryTitle')}</p>
        {#if outgoing.body}
          <SafeMarkdown source={outgoing.body} />
        {:else}
          <p class="hint">{t('previewNoBody')}</p>
        {/if}
      </div>
      <div class="part">
        <p class="section-title">{t('previewComments')} · {outgoing.comments.length}</p>
        {#each outgoing.comments as comment (`${comment.path}:${comment.line}:${comment.body}`)}
          <div class="comment">
            <p class="mono where">
              {comment.path}:{comment.startLine ? `${comment.startLine}–` : ''}{comment.line}
            </p>
            <SafeMarkdown source={comment.body} />
          </div>
        {:else}
          <p class="hint">{t('previewNoComments')}</p>
        {/each}
      </div>
    {/if}
  </div>
  <footer>
    <button type="button" onclick={() => dialog?.close()}>{t('previewBack')}</button>
    <button type="button" class="primary" disabled={!outgoing || posting} onclick={publish}>
      {t(postKey[view.drift.kind])}
    </button>
  </footer>
</dialog>

<style>
  dialog {
    width: min(760px, calc(100vw - 48px));
    max-height: calc(100vh - 80px);
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--fg);
    box-shadow: 0 24px 60px rgb(0 0 0 / 40%);
  }

  dialog[open] {
    display: grid;
    grid-template-rows: auto 1fr auto;
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 45%);
  }

  dialog header,
  dialog footer {
    padding: 14px 18px;
  }

  dialog header {
    border-bottom: 1px solid var(--border);
    display: grid;
    gap: 2px;
  }

  h2 {
    font-size: 16px;
  }

  .content {
    overflow-y: auto;
    padding: 14px 18px;
    display: grid;
    gap: 16px;
    align-content: start;
  }

  .part {
    display: grid;
    gap: 8px;
  }

  .comment {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 10px 12px;
    display: grid;
    gap: 6px;
  }

  .where {
    color: var(--muted);
  }

  code {
    font-family: var(--mono);
    font-size: 12px;
  }

  dialog footer {
    border-top: 1px solid var(--border);
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .bar {
    position: sticky;
    bottom: 0;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
    border-radius: var(--radius) var(--radius) 0 0;
    border-bottom: 0;
    box-shadow: 0 -8px 24px rgb(0 0 0 / 18%);
  }

  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    align-items: center;
  }

  legend {
    float: left;
    padding: 0;
    margin-right: 10px;
  }

  /* The verdict is one choice of three: a segmented control. */
  .option {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 5px 12px;
    border: 1px solid var(--border-strong);
    margin-left: -1px;
    cursor: pointer;
    transition: background-color var(--ease);
  }

  .option:first-of-type {
    border-radius: var(--radius-sm) 0 0 var(--radius-sm);
  }

  .option:last-of-type {
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  }

  .option:hover {
    background: var(--hover);
  }

  .option:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .option input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .option.chosen {
    position: relative;
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--accent);
    font-weight: 600;
  }

  .post {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-left: auto;
  }
</style>
