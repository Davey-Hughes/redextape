import { encodings, fieldWidths } from '../../pkg/redextape_wasm.js'
import { ASM_COPY } from './asm-view'
import { fieldWidthControl } from './field-width'
import type { FlagsBox, FlagsPort } from './flags-box'
import { MC_TARGETS, type McTarget } from './protocol'
import { type Family, fallbackOf, parseLine, refusal, setIn, takenLine, withFlag } from './view-flags'
import type { ViewMenu } from './view-header'

/**
 * A view's flags as settings in its `⋯` menu, for a reader who does not know the flags' names. Each group shows what
 * the line itself sets, and a pick rewrites that flag where it stands in the line in force, whatever is typed in `box`.
 * `--opt` and `--reg-tapes` have no setting here: the box takes them.
 *
 * `sync`, for the view to call on every render, brings the groups to a line changed elsewhere. `intent` is told of a
 * target that a pointer rests on or that takes the focus, which the user may be about to pick.
 */
export function flagsMenu(
  menu: ViewMenu,
  on: FlagsPort,
  box: Pick<FlagsBox, 'sync' | 'say'>,
  intent?: (target: McTarget) => void,
): { sync(): void } {
  const syncs: (() => void)[] = []
  let shown = on.current()
  const syncAll = (): void => {
    shown = on.current()
    // EVERY GROUP, as one flag can move another's default: Cranelift's follows the level.
    for (const sync of syncs) sync()
  }
  const set = (family: Family, text: string): void => {
    const line = withFlag(on.current(), family, text)
    const parsed = parseLine(on.kind, line)
    if (parsed.ok) on.apply(line)
    box.sync()
    syncAll()
    // A line near the longest a view takes may have no room for one more flag.
    if (!parsed.ok) box.say(refusal(on.kind, parsed))
  }
  /**
   * `choices` are each a value, its name, what it gives where the name says too little, and what to do as it looks
   * about to be picked.
   */
  const toggles = (
    label: string,
    family: Family,
    flag: string,
    choices: readonly (readonly [value: string, name: string, hint?: string, intent?: () => void])[],
  ) => {
    const group = menu.addToggles({
      label,
      choices: choices.map(([value, name, hint = '', intent]) => ({ value, label: name, hint, intent })),
      set: () => setIn(on.current(), family),
      fallback: () => fallbackOf(on.kind, on.current(), family),
      press: (value) => set(family, value === null ? '' : `${flag}${value}`),
    })
    syncs.push(group.sync)
  }

  toggles(
    'optimization',
    'level',
    '-O',
    ['0', '1', '2'].map((level) => [level, `-O${level}`] as const),
  )
  if (on.kind === 'tm') {
    toggles(
      'encoding',
      'encoding',
      '--encoding ',
      (encodings() as string[]).map((name) => [name, name]),
    )
    const width = fieldWidthControl({
      widths: fieldWidths() as number[],
      current: () => takenLine('tm', on.current()).field_width,
      choose: (cells) => {
        // THE BOX APPLIES AN ENTRY STILL IN IT AS IT LEAVES THE MENU, for the focus leaves it, and nobody chose that.
        if (hasWidth()) set('width', cells === null ? '' : `--field-width ${cells}`)
      },
    })
    width.el.classList.add('view-menu-group')
    /** Whether the line's machine has a width: a symbolic one's cells hold whole numbers. */
    const hasWidth = (): boolean => fallbackOf('tm', on.current(), 'width') !== ''
    const item = menu.addControl(width.el, width.sync, hasWidth)
    syncs.push(item.sync)
  }
  if (on.kind === 'clif') {
    toggles('Cranelift', 'cranelift', '--cranelift-opt ', [
      ['none', 'as built', "redextape's lowering, before Cranelift's passes"],
      ['speed', 'optimized', "Cranelift's output after its passes, the same for every target"],
    ])
  }
  if (on.kind === 'asm') {
    // NO HINTS HERE: a clif view's are of the clif, and the machine code made from it is another for each target.
    toggles('Cranelift', 'cranelift', '--cranelift-opt ', [
      ['none', 'as built'],
      ['speed', 'optimized'],
    ])
    const hint = { 'x86-64': ASM_COPY.x86Hint, arm64: ASM_COPY.arm64Hint }
    toggles(
      'target',
      'target',
      '--target ',
      MC_TARGETS.map((target) => [target, target, hint[target], () => intent?.(target)] as const),
    )
    // A RADIO GROUP, NOT TOGGLES: no flag names the emitter, so there is none to leave out.
    menu.addGroup({
      label: 'emitter',
      choices: [
        { value: 'clif', label: 'clif' },
        { value: 'llvm', label: 'llvm', disabled: () => ASM_COPY.llvmTooltip },
      ],
      current: () => 'clif',
      pick: () => {},
    })
  }
  return {
    sync() {
      if (on.current() !== shown) syncAll()
    },
  }
}
