// Maps backend enum values to message keys, so screens stay free of string switches.
import type {
  ChecksState,
  Effort,
  ErrorKind,
  InboxList,
  InvalidReason,
  Mode,
  PreviousStatusKind,
  PrStage,
  RejectReason,
  ReviewState,
  RunStatus,
  SeverityLevel,
  Turn,
  Verdict,
} from '../types';
import type { MessageKey } from './en';
import { t } from './index';

export const listKey: Record<InboxList, MessageKey> = {
  needsMyReview: 'listNeedsMyReview',
  updatedAfterMyReview: 'listUpdatedAfterMyReview',
  changesRequested: 'listChangesRequested',
  readyToMerge: 'listReadyToMerge',
};

export const stageKey: Record<PrStage, MessageKey> = {
  open: 'stageOpen',
  draft: 'stageDraft',
  merged: 'stageMerged',
  closed: 'stageClosed',
};

export const turnKey: Record<Turn, MessageKey> = {
  mine: 'turnMine',
  others: 'turnOthers',
  approved: 'turnApproved',
};

export const turnHintKey: Record<Turn, MessageKey> = {
  mine: 'turnMineHint',
  others: 'turnOthersHint',
  approved: 'turnApprovedHint',
};

export const checksKey: Record<ChecksState, MessageKey> = {
  passing: 'checksPassing',
  failing: 'checksFailing',
  running: 'checksRunning',
};

export const effortKey: Record<Effort, MessageKey> = {
  auto: 'effortAuto',
  low: 'effortLow',
  medium: 'effortMedium',
  high: 'effortHigh',
  xhigh: 'effortXhigh',
};

export const reviewStateKey: Record<ReviewState, MessageKey> = {
  approved: 'stateApproved',
  changesRequested: 'stateChangesRequested',
  commented: 'stateCommented',
  dismissed: 'stateDismissed',
  pending: 'statePending',
};

export const statusKey: Record<RunStatus, MessageKey> = {
  preparing: 'statusPreparing',
  running: 'statusRunning',
  ready: 'statusReady',
  invalid: 'statusInvalid',
  posted: 'statusPosted',
  abandoned: 'statusAbandoned',
};

// Well-known level ids; any other id is shown as it is, unless the user named the level.
const levelKey: Partial<Record<string, MessageKey>> = {
  critical: 'severityCritical',
  major: 'severityMajor',
  minor: 'severityMinor',
  nit: 'severityNit',
  warning: 'severityWarning',
  suggestion: 'severitySuggestion',
};

export function levelName(level: SeverityLevel): string {
  const key = levelKey[level.id];
  return level.name ?? (key ? t(key) : level.id);
}

export type LevelTone = 'danger' | 'warn' | 'muted';

/** Colour only: blocking levels are red, other threads amber, notes in the review text muted. */
export function levelTone(level: SeverityLevel): LevelTone {
  if (level.blocksMerge) {
    return 'danger';
  }
  return level.postedAs === 'thread' ? 'warn' : 'muted';
}

export const errorKey: Record<ErrorKind, MessageKey> = {
  invalidUrl: 'errorInvalidUrl',
  notFound: 'errorNotFound',
  unauthorized: 'errorUnauthorized',
  ssoRequired: 'errorSsoRequired',
  hostFailed: 'errorHostFailed',
  noClone: 'errorNoClone',
  noEditor: 'errorNoEditor',
  codeGone: 'errorCodeGone',
  activeRunExists: 'errorActiveRunExists',
  prepareFailed: 'errorPrepareFailed',
  rejected: 'errorRejected',
  pendingReviewExists: 'errorPendingReviewExists',
  prChanged: 'errorPrChanged',
  outputChanged: 'errorOutputChanged',
  verdictNotAllowed: 'errorVerdictNotAllowed',
  emptySummary: 'errorEmptySummary',
  badRepository: 'errorBadRepository',
  badSeverityLevels: 'errorBadSeverityLevels',
  badJiraSettings: 'errorBadJiraSettings',
  invalidInput: 'errorInvalidInput',
  internal: 'errorInternal',
};

export const modeKey: Record<Mode, MessageKey> = {
  quick: 'modeQuick',
  standard: 'modeStandard',
  deep: 'modeDeep',
  're-review': 'modeReReview',
};

export const previousKey: Record<PreviousStatusKind, MessageKey> = {
  fixed: 'previousFixed',
  not_fixed: 'previousNotFixed',
  obsolete: 'previousObsolete',
};

export const verdictKey: Record<Verdict, MessageKey> = {
  APPROVE: 'verdictApprove',
  COMMENT: 'verdictComment',
  REQUEST_CHANGES: 'verdictRequestChanges',
};

export const invalidKey: Record<InvalidReason, MessageKey> = {
  notJson: 'invalidNotJson',
  notAnObject: 'invalidNotAnObject',
  findingsNotArray: 'invalidFindingsNotArray',
  runIdMismatch: 'invalidRunIdMismatch',
  headShaMismatch: 'invalidHeadShaMismatch',
};

export const rejectKey: Record<RejectReason['kind'], MessageKey> = {
  invalidField: 'rejectInvalidField',
  fileNotInDiff: 'rejectFileNotInDiff',
  noCommentableLines: 'rejectNoCommentableLines',
  linesOutsideDiff: 'rejectLinesOutsideDiff',
  refuted: 'rejectRefuted',
};
