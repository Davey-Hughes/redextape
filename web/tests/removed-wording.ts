/**
 * Words the step line, the continue button, the readout and the help page no longer show, which the absence tests import
 * from here alone, so that a count of them over `web/tests` can leave this file out and still mean that no test reads
 * them as current wording.
 */
export const REMOVED_STEP_WORDS = [
  '(oldest kept',
  'raise the step cap',
  'spent its step budget',
  'keep recording',
  'history is full',
] as const

/** The help page's: the recording it offered to keep going, and the budget that stopped it. */
export const REMOVED_HELP_WORDS = ['keep recording', 'budget allows'] as const
