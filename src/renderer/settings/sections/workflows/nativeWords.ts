/** What the Rust app says where the Electron app's words would be wrong for it (native/app/src/workflows_page.rs). */
import type { WorkflowRunRefusal } from '@shared/hive/workflowPage';
import type { WorkflowImportRefusal } from '@shared/hive/workflowTransfer';

export const NATIVE_RUN_WORDS: Partial<Record<WorkflowRunRefusal, string>> = {
  'not-runnable': 'It can’t run here: a step is blocked or needs the Electron app.',
  'too-long': 'It is too long to show in one system window, so nothing was run.',
};

export const NATIVE_IMPORT_WORDS: Partial<Record<WorkflowImportRefusal, string>> = {
  'not-runnable': 'A step needs the Electron app, so nothing was imported.',
  'too-long': 'It is too long to show whole, so nothing was imported.',
};

export const NATIVE_WAITING = 'Waiting for you in the system window.';
