<script lang="ts">
  import { t } from '../../lib/i18n';
</script>

<section class="empty">
  <h1>{t('inboxEmptyTitle')}</h1>
  <p>{t('inboxEmptyHint')}</p>
</section>

<style>
  .empty {
    display: grid;
    place-content: center;
    text-align: center;
    height: 100%;
  }

  h1 {
    margin: 0 0 4px;
    font-size: 20px;
  }

  p {
    margin: 0;
    color: var(--muted);
  }
</style>
