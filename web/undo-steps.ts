/** The versions undo and redo lead to, the next one last. */
export interface UndoSteps {
  undo: string[];
  redo: string[];
}
export const NO_STEPS: UndoSteps = { undo: [], redo: [] };

/** The steps after the version `left` made way for another one, by undo, by redo or by a new edit. */
export function stepsAfter({ undo, redo }: UndoSteps, left: string, by: 'edit' | 'undo' | 'redo'): UndoSteps {
  if (by === 'undo') return { undo: undo.slice(0, -1), redo: [...redo, left] };
  return { undo: [...undo, left], redo: by === 'redo' ? redo.slice(0, -1) : [] };
}
