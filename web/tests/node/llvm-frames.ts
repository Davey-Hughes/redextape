import type { LlvmProgram, LlvmState } from '../../src/types'

/** An llvm frame that stands at line 1 of `LLVM_PROGRAM`, its one instruction, but for what `over` says. */
export const llvmFrame = (over: Partial<LlvmState> = {}): LlvmState => ({
  step: 0,
  at: 1,
  next: 1,
  pc: 0,
  in_setup: false,
  temps: [],
  slots: [],
  slots_len: 0,
  wrote: null,
  returned: null,
  depth: 1,
  frames: [],
  heap_len: 0,
  cells: [],
  result: null,
  box_len: 0,
  boxes: [],
  ...over,
})

/** A module of one function and one instruction, of rxm's pc 0, and no setup for the listing to mark. */
export const LLVM_PROGRAM: LlvmProgram = {
  listing: {
    functions: [{ name: 'main', label: '$main', first_line: 0 }],
    lines: [
      { text: 'define i64 @main() {', pc: null },
      { text: '  ret i64 0', pc: 0 },
      { text: '}', pc: null },
    ],
  },
  setups: [],
  temps_room: 0,
}
