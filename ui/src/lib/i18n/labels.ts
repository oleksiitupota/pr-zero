// Maps backend enum values to message keys, so screens stay free of string switches.
import type { ErrorKind, InvalidReason, RejectReason, RunStatus, Severity, Verdict } from '../types';
import type { MessageKey } from './en';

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
  activeRunExists: 'errorActiveRunExists',
  prepareFailed: 'errorPrepareFailed',
  rejected: 'errorRejected',
  pendingReviewExists: 'errorPendingReviewExists',
  verdictNotAllowed: 'errorVerdictNotAllowed',
  emptySummary: 'errorEmptySummary',
  invalidInput: 'errorInvalidInput',
  internal: 'errorInternal',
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
};
