export const en = {
  appName: 'PR Zero',
  inboxEmptyTitle: 'Inbox zero',
  inboxEmptyHint: 'No pull requests need your attention.',
  versionLabel: 'Version',
  loadError: 'Could not load app info.',
} as const;

export type MessageKey = keyof typeof en;
