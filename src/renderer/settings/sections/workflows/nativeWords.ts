/** What the Rust app says where the Electron app's words would be wrong for it (native/app/src/workflows_page.rs). */
import type { WorkflowEditRefusal } from '@shared/hive/workflowEdit';
import type { WorkflowRunRefusal } from '@shared/hive/workflowPage';
import type {
  WorkflowRecordRefusal,
  WorkflowRecordStartRefusal,
} from '@shared/hive/workflowRecording';
import type { WorkflowImportRefusal } from '@shared/hive/workflowTransfer';

export const NATIVE_RUN_WORDS: Partial<Record<WorkflowRunRefusal, string>> = {
  'not-runnable': 'It can’t run here: a step is blocked or needs the Electron app.',
  'too-long': 'It is too long to show in one system window, so nothing was run.',
};

export const NATIVE_IMPORT_WORDS: Partial<Record<WorkflowImportRefusal, string>> = {
  'not-runnable': 'A step needs the Electron app, so nothing was imported.',
  'too-long': 'It is too long to show whole, so nothing was imported.',
};

export const NATIVE_RECORD_START_WORDS: Partial<Record<WorkflowRecordStartRefusal, string>> = {
  busy: 'A recording is on or waits already.',
  unavailable: 'Recording could not start.',
};

export const NATIVE_RECORD_WORDS: Partial<Record<WorkflowRecordRefusal, string>> = {
  busy: 'Close the old Beekeeper or the open window, then save again.',
  nothing: 'No command that a workflow can hold was recorded.',
  'not-runnable': 'A step can’t run here, so nothing was kept.',
  'too-long': 'It is too long to show whole, so nothing was kept.',
};

export const NATIVE_EDIT_WORDS: Partial<Record<WorkflowEditRefusal, string>> = {
  busy: 'Close the old Beekeeper or the open window, then save again.',
  'not-runnable': 'A step can’t run with that value, so nothing was changed.',
  'too-long': 'It is too long to show whole, so nothing was changed.',
};

export const NATIVE_WAITING = 'Waiting for you in the system window.';
