// Maps backend enum values to message keys, so screens stay free of string switches.
import type {
  Effort,
  ErrorKind,
  InboxList,
  InvalidReason,
  Mode,
  PreviousStatusKind,
  RejectReason,
  ReviewState,
  RunStatus,
  Severity,
  Verdict,
} from '../types';
import type { MessageKey } from './en';

export const listKey: Record<InboxList, MessageKey> = {
  needsMyReview: 'listNeedsMyReview',
  updatedAfterMyReview: 'listUpdatedAfterMyReview',
  changesRequested: 'listChangesRequested',
  readyToMerge: 'listReadyToMerge',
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

export const severityKey: Record<Severity, MessageKey> = {
  CRITICAL: 'severityCritical',
  WARNING: 'severityWarning',
  SUGGESTION: 'severitySuggestion',
};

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
