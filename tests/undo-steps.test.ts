import { expect, it } from 'vitest';
import { NO_STEPS, stepsAfter } from '../web/undo-steps.js';

it('walks back and forth between versions and forgets the way forward after an edit', () => {
  // The document went v1 -> v2 -> v3 by two edits.
  const edited = stepsAfter(stepsAfter(NO_STEPS, 'v1', 'edit'), 'v2', 'edit');
  expect(edited).toEqual({ undo: ['v1', 'v2'], redo: [] });
  // Undo restores the content of v2 as v4, a second undo that of v1 as v5.
  const undone = stepsAfter(stepsAfter(edited, 'v3', 'undo'), 'v4', 'undo');
  expect(undone).toEqual({ undo: [], redo: ['v3', 'v4'] });
  const redone = stepsAfter(undone, 'v5', 'redo');
  expect(redone).toEqual({ undo: ['v5'], redo: ['v3'] });
  expect(stepsAfter(redone, 'v6', 'edit')).toEqual({ undo: ['v5', 'v6'], redo: [] });
});
