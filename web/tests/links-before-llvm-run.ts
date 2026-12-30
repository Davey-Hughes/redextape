import { FIRST_LOAD } from '../src/examples'
import { linkOfJson } from './link-before-flags'

/**
 * Links as a page wrote them while an llvm view had no run of its own and showed the rxm run at its flags. The step of
 * the first rxm or llvm view is under `rxm`, and each other such view on another run has its own in `steps`, where an
 * llvm view's is a step of an rxm run too. **THE PAYLOAD IS THAT PAGE'S, FIELD BY FIELD**: such links are kept and
 * shared, and are to go on opening. In each, the rxm run of `FIRST_LOAD` stands at step 30 at `-O0` and at 20 at `-O2`.
 */
const link = (views: readonly (readonly [id: string, pane: string, line?: string])[], steps: object): string => {
  const children = [['source', 'source'] as const, ...views].map(([id, pane]) => ({ kind: 'leaf', id, pane }))
  const flags = views.flatMap(([id, kind, line]) => (line === undefined ? [] : [[id, { kind, line }] as const]))
  const workspace = JSON.stringify({
    version: 2,
    tree: { kind: 'split', dir: 'row', sizes: children.map(() => 1 / children.length), children },
    switches: { steps: 'view', views: 'tiles', readout: 'strip' },
    speed: 8,
    focused: 'source',
    panels: {},
    inspector: true,
    display: {},
    tmDisplay: {},
    clifDisplay: {},
    asmDisplay: {},
    flags: Object.fromEntries(flags),
  })
  return JSON.stringify({ version: 1, program: FIRST_LOAD.text, encoding: 'binary', flags: true, workspace, ...steps })
}

/** The payload of each such link, by the rxm and llvm views it shows, in their order. */
export const PAYLOADS_BEFORE_LLVM_RUN = {
  'llvm at -O2': link([['llvm-0', 'llvm', '-O2']], { positions: { lambda: 5, rxm: 20, tm: 9 } }),
  'llvm at -O2, rxm': link(
    [
      ['llvm-0', 'llvm', '-O2'],
      ['rxm-0', 'rxm'],
    ],
    { positions: { lambda: 5, rxm: 20, tm: 9 }, steps: { 'rxm-0': 30 } },
  ),
  'rxm, llvm at -O2': link(
    [
      ['rxm-0', 'rxm'],
      ['llvm-0', 'llvm', '-O2'],
    ],
    { positions: { lambda: 5, rxm: 30, tm: 9 }, steps: { 'llvm-0': 20 } },
  ),
  'llvm at -O2, rxm, rxm at -O2': link(
    [
      ['llvm-0', 'llvm', '-O2'],
      ['rxm-0', 'rxm'],
      ['rxm-1', 'rxm', '-O2'],
    ],
    { positions: { lambda: 5, rxm: 20, tm: 9 }, steps: { 'rxm-0': 30 } },
  ),
} as const

export type LinkBeforeLlvmRun = keyof typeof PAYLOADS_BEFORE_LLVM_RUN

export const linkBeforeLlvmRun = (views: LinkBeforeLlvmRun): Promise<string> =>
  linkOfJson(PAYLOADS_BEFORE_LLVM_RUN[views])
