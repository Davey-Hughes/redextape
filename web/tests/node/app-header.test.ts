import { describe, expect, it } from 'vitest'
import {
  KIND_GLOSS,
  NARROW_WINDOW,
  NARROW_WINDOW_REM,
  SWITCH_ROWS,
  shownSentence,
  toggleSentence,
  toggleTitle,
} from '../../src/app-header'
import { HEADER_ORDER, KIND_WORD } from '../../src/layout'
import { LLVM_COPY } from '../../src/llvm-view'
import { readRelative } from './read-fixture'

/**
 * THE HEADER'S TWO SENTENCES ABOUT THE VIEWS — the view layouts spec §6: what a `views` toggle says of the views it
 * stands for, and what the live region is told a switch shows. Each is a function of its arguments alone, so the
 * words are held here and the browser tier holds that the page says them.
 */

describe('toggleSentence', () => {
  it('says one view of a kind as the view', () => {
    expect(toggleSentence('tm', 1, 'shown')).toBe('hide the TM view')
    expect(toggleSentence('lambda', 1, 'hidden')).toBe('show the λ view')
    expect(toggleSentence('source', 1, 'only')).toBe('the source view is the only one shown — one view stays')
  })

  /**
   * A toggle hides or shows every view of its kind, so two are said as two. **AND WHAT STAYS IS THEN ONE KIND OF VIEW,
   * NOT ONE VIEW**: the singular's reason, word for word, would be said of two views that both stay.
   */
  it('says two views of a kind with their number, and as the only ones shown, where one kind of view stays', () => {
    expect(toggleSentence('tm', 2, 'shown')).toBe('hide the 2 TM views')
    expect(toggleSentence('rxm', 3, 'hidden')).toBe('show the 3 rxm views')
    expect(toggleSentence('tm', 2, 'only')).toBe('the 2 TM views are the only ones shown — one kind of view stays')
    expect(toggleSentence('lambda', 3, 'only')).toBe('the 3 λ views are the only ones shown — one kind of view stays')
  })
})

/** What the rxm toggle's tooltip says the view is, under the sentence of what a press does. */
const RXM_IS = "redextape's register machine: the IR between the source and the Turing machine"

describe('toggleTitle', () => {
  it('is the sentence alone for the source, λ and TM toggles', () => {
    expect(toggleTitle('source', 1, 'only')).toBe('the source view is the only one shown — one view stays')
    expect(toggleTitle('lambda', 1, 'hidden')).toBe('show the λ view')
    expect(toggleTitle('tm', 2, 'shown')).toBe('hide the 2 TM views')
  })

  it('says under the sentence, for rxm, what the view is: redextape’s register machine, between the source and the TM', () => {
    expect(toggleTitle('rxm', 1, 'hidden')).toBe(`show the rxm view\n${RXM_IS}`)
    expect(toggleTitle('rxm', 2, 'shown')).toBe(`hide the 2 rxm views\n${RXM_IS}`)
    expect(toggleTitle('rxm', 1, 'only')).toBe(`the rxm view is the only one shown — one view stays\n${RXM_IS}`)
  })
})

/** What the llvm toggle's tooltip says the view is, under the sentence of what a press does. */
const LLVM_IS =
  "the module the LLVM backend builds, before LLVM's passes, for x86-64 Linux, written by redextape and held in CI to" +
  " LLVM's own print"

describe('the llvm toggle', () => {
  it('names the view by its word, llvm, and says under the sentence what the view is', () => {
    expect(toggleSentence('llvm', 1, 'hidden')).toBe('show the llvm view')
    expect(toggleTitle('llvm', 1, 'hidden')).toBe(`show the llvm view\n${LLVM_IS}`)
    expect(toggleTitle('llvm', 2, 'shown')).toBe(`hide the 2 llvm views\n${LLVM_IS}`)
  })
})

describe('the help page', () => {
  it('says what the rxm, CLIF and asm views are where it names the views', () => {
    expect(readRelative('../../help.html').replace(/\s+/g, ' ')).toContain(
      '<strong>TM</strong>, <strong>rxm</strong>, <strong>clif</strong>, <strong>llvm</strong> and <strong>asm</strong>.' +
        " The rxm view shows redextape's register" +
        " machine, the IR between the source and the Turing machine: its control flow becomes the machine's states," +
        " and its registers, stack and heap become the machine's tapes. A software interpreter steps it, and it is" +
        " not x86, ARM, WebAssembly or LLVM output. The clif view shows Cranelift's IR: what the native backends" +
        ' build from the rxm program, stepped one clif instruction at a time by the rules the compiled program runs' +
        " by. Its <strong>as built</strong> and <strong>optimised</strong> buttons switch between redextape's" +
        " lowering before Cranelift's passes and Cranelift's output at every opt level from O1 up, the same for every" +
        ' target. Its step cap' +
        " counts loop iterations, as the compiled program's does, not instructions. The llvm" +
        " view shows the module the LLVM backend builds, before LLVM's passes, for x86-64 Linux, written by" +
        " redextape and held in CI to LLVM's own print; the <a" +
        ' href="https://github.com/Davey-Hughes/redextape/blob/main/crates/redextape-native/src/ll_text.rs">writer\'s' +
        " source</a> is on GitHub. It draws the rxm run, so its step bar is the rxm view's, and a line that comes" +
        ' from an rxm instruction links it. A step runs one rxm instruction, not one line. The module writes each' +
        ' instruction as a block named for its place in the rxm program, such as i10:, with its lines under the label' +
        " and, after the function's exit, a cont block for each runtime check it makes, where it carries on once the" +
        ' check passes. All of those lines are that one step, and none of them is a step of its own. While the run' +
        ' can move, the outlined label is the instruction about to run, and a screen reader reads it as runs next.' +
        ' The tinted lines are those of every rxm instruction written for the same part of the source as that' +
        ' instruction, as the rxm view tints them: some of them may have run already and some not yet. Following' +
        ' keeps the block of the instruction about to run in view, not its cont blocks. The view has no registers,' +
        " call stack or heap of its own: the run is rxm's, and the rxm view shows its state. The asm view shows the" +
        ' emitted machine code, stepped one CPU instruction at a time: on x86-64, an instruction stepper runs the' +
        ' machine code Cranelift emits, with calls into the runtime atomic, and arm64 shows linked disassembly. At' +
        ' the end' +
        ' of a run that halts, faults, or finds its call stack, heap or saved call frames full, where nothing runs' +
        ' next, the rxm, clif, llvm and asm listings and the state' +
        " diagram's program level show the row the run stopped on. In the llvm view that row is the block of the" +
        ' instruction the run stopped on, where it has one, kept in view with no label outlined as runs next, though' +
        ' the lines written for its part of the source can stay tinted. In the TM, rxm, clif, llvm and asm views,' +
        ' a value,' +
        ' an instruction or a line cut' +
        " short reads whole in a tooltip while the pointer rests on it. The rxm view gives its registers the room the run's widest value" +
        ' has needed, so a register is cut only where its panel is narrower than the value with its name, and the' +
        " clif view gives its values the room of a 20-digit value from the run's first step, so a longer value" +
        ' never moves them. A call stack or heap line too long for its panel goes on below, indented. Each' +
        ' combination of views keeps its own arrangement,',
    )
  })

  it('holds each clause of the rxm tooltip’s gloss, so the page and the tooltip say one thing', () => {
    const help = readRelative('../../help.html').replace(/\s+/g, ' ')
    expect(KIND_GLOSS.rxm).not.toBeNull()
    for (const clause of String(KIND_GLOSS.rxm).split(': ')) expect(help).toContain(clause)
  })

  /**
   * **THE PAGE SAYS WHAT THE LLVM VIEW IS IN THE GLOSS'S WORDS, AND LINKS ITS WRITER** (LLVM IR view design §4,
   * *Help*): the file on the repository's GitHub page, at `main`, since the page cannot know the build's commit.
   */
  it('holds the llvm tooltip’s gloss whole, and links the writer’s source', () => {
    const help = readRelative('../../help.html').replace(/\s+/g, ' ')
    expect(KIND_GLOSS.llvm).not.toBeNull()
    expect(help.replace(/<[^>]+>/g, '')).toContain(`The llvm view shows ${KIND_GLOSS.llvm};`)
    expect(help).toContain(
      '<a href="https://github.com/Davey-Hughes/redextape/blob/main/crates/redextape-native/src/ll_text.rs">',
    )
  })

  /**
   * **THE PAGE SAYS WHAT THE LLVM LISTING'S DESCRIPTION SAYS, AND THE REST** (`LLVM_COPY.steps`): a step is one rxm
   * instruction, its lines are not steps of their own, the outline is the label of the one about to run, the tint is a
   * part of the source's instructions, some of which may not have run, following keeps the block in view and not its
   * `cont` blocks, the end reads nothing next, and the view has no machine state of its own. Held to what each says,
   * not to the paragraph's words.
   */
  it('says what a step of the llvm view is and what its listing marks, as the listing’s description does', () => {
    const text = readRelative('../../help.html')
      .replace(/<[^>]+>/g, '')
      .replace(/\s+/g, ' ')
    const start = text.indexOf('The llvm view shows')
    // THE END FOUND, OR THE SLICE IS NOT THE PARAGRAPH: an end not found is -1, and the slice then runs to the page's
    // end, where every assertion below can still pass.
    const end = text.indexOf('In the TM, rxm, clif, llvm and asm views')
    expect(end, 'precondition: the sentence after the llvm paragraph found').toBeGreaterThan(start)
    const llvm = text.slice(start, end)
    expect(llvm, 'precondition: the llvm paragraph found').toMatch(/^The llvm view shows .* In the llvm view /)
    for (const said of [
      'a step runs one rxm instruction, not one line',
      'the outlined label is the instruction about to run',
      'the tinted lines are those of every rxm instruction written for the same part of the source as that instruction',
    ]) {
      expect(llvm.toLowerCase()).toContain(said)
      expect(LLVM_COPY.steps.toLowerCase(), 'the description says it too').toContain(said)
    }
    expect(llvm).toMatch(/such as i10:/)
    expect(llvm).toMatch(/cont block/)
    expect(llvm).toMatch(/none of them is a step of its own/)
    expect(llvm).toMatch(/some of them may have run already and some not yet/)
    expect(llvm).toMatch(/Following keeps the block of the instruction about to run in view, not its cont blocks/)
    expect(llvm).toMatch(/a screen reader reads it as runs next/)
    expect(llvm).toMatch(
      /In the llvm view that row is the block of the instruction the run stopped on, where it has one/,
    )
    expect(llvm).toMatch(/kept in view with no label outlined as runs next/)
    expect(llvm).toMatch(/no registers, call stack or heap of its own/)
    expect(llvm).not.toMatch(/each line is a step|one llvm (line|instruction) at a time|stepped one llvm/i)
  })

  /** The workspace menu draws its `tiles`/`stage` row under that row's label, so a bold label sends a reader to it. */
  it('names the toggles without the label of the workspace menu’s views row', () => {
    const help = readRelative('../../help.html').replace(/\s+/g, ' ')
    const sentence = help.match(/[^.]*choose which views are shown[^.]*/)?.[0] ?? ''
    expect(sentence, 'the sentence that lists the toggles').toContain('<strong>clif</strong>')
    expect(sentence, 'the sentence that lists the toggles').toContain('<strong>asm</strong>')
    // IN THE HEADER'S ORDER, EVERY TOGGLE BY ITS WORD: what the page says runs left to right as the buttons do.
    expect([...sentence.matchAll(/<strong>([^<]+)<\/strong>/g)].map((m) => m[1])).toEqual(
      HEADER_ORDER.map((kind) => KIND_WORD[kind]),
    )
    const label = SWITCH_ROWS.find((r) => r.key === 'views')?.label
    expect(label).toBe('views')
    expect(sentence).not.toContain(`<strong>${label}</strong>`)
  })

  /** Each clause and sentence, read against the page's text as a reader sees it, its markup gone. */
  it('holds each clause of the CLIF and asm tooltips’ glosses', () => {
    const help = readRelative('../../help.html')
      .replace(/<[^>]+>/g, '')
      .replace(/&amp;/g, '&')
      .replace(/\s+/g, ' ')
    expect(KIND_GLOSS.clif).not.toBeNull()
    for (const clause of String(KIND_GLOSS.clif).split(/: |\. /)) expect(help).toContain(clause)

    expect(KIND_GLOSS.asm).not.toBeNull()
    for (const clause of String(KIND_GLOSS.asm).split(/: |\. /)) expect(help).toContain(clause)
  })
})

describe('shownSentence', () => {
  it('says one kind alone, two with and, and more with commas, in the header’s order', () => {
    expect(shownSentence(['tm'])).toBe('showing TM')
    expect(shownSentence(['tm', 'source'])).toBe('showing source and TM')
    expect(shownSentence(['tm', 'lambda', 'source'])).toBe('showing source, λ and TM')
    expect(shownSentence(['tm', 'lambda', 'rxm', 'source'])).toBe('showing source, λ, TM and rxm')
  })
})

/**
 * **THE WIDTH THAT MOVES THE TOGGLES IS WRITTEN THREE TIMES**, in a module, a stylesheet and a page, and neither of
 * the last two can import the first (`NARROW_WINDOW`'s doc). The last two are read as text here.
 */
describe('the window too narrow for the views toggles', () => {
  /** The rule keeps a group still in the header off the page, before `main.ts` has moved it into the workspace menu. */
  it('is one query in main.ts and in the stylesheet’s rule', () => {
    expect(NARROW_WINDOW).toBe(`(max-width: ${NARROW_WINDOW_REM}rem)`)
    const rules = [
      ...readRelative('../../src/style.css').matchAll(
        /@media ([^{]+?) \{\s*\.bar > \.views-shown \{\s*display: none;\s*\}\s*\}/g,
      ),
    ].map(([, query]) => query)
    expect(rules, 'the media rule that keeps a .views-shown still in the header off the page').toEqual([NARROW_WINDOW])
  })

  /** A rem is 16 px at a browser's default text size, which is the size the page gives the width at. */
  it('is the width the help page gives a reader, in pixels', () => {
    expect(readRelative('../../help.html').replace(/\s+/g, ' ')).toContain(
      `A window about ${NARROW_WINDOW_REM * 16} px wide or narrower, at the browser's usual text size, has no room for the buttons; the workspace menu holds them there, in its <strong>show</strong> row.`,
    )
  })
})

/**
 * **THE HEADER'S POPOVER BUTTONS ARE DISCLOSURES, NOT MENU BUTTONS.** Their popovers hold buttons, selects and links,
 * with no `menuitem` and no arrow keys between them, so none claims `aria-haspopup`, which a screen reader announces as
 * a menu; each still names the popover it opens and says whether it is open. The page's own markup, since the browser
 * tier mounts a copy of it.
 */
describe('the header’s popover buttons', () => {
  it('claim no menu, and each names its popover and says whether it is open', () => {
    const page = readRelative('../../index.html')
    expect(page).not.toContain('aria-haspopup')
    for (const id of ['workspace', 'hidden-views', 'examples', 'share', 'about', 'settings']) {
      const button = new RegExp(`<button[^>]*\\bid="${id}"[^>]*>`).exec(page)?.[0] ?? ''
      expect(button, `#${id}`).toContain(`aria-controls="${id}-menu"`)
      expect(button, `#${id}`).toContain('aria-expanded="false"')
    }
  })
})

/**
 * **`hidden ▾` STANDS RIGHT AFTER THE `views` TOGGLES' GROUP, OUTSIDE IT**. In a wide window that is beside the
 * toggles; in a narrow one `main.ts`'s `placeToggles` moves the group into the workspace menu, which leaves `hidden ▾`
 * beside the workspace menu's button, in the header, where no other popover has to be open to reach it. Each id once,
 * in the page's order.
 */
describe('hidden ▾', () => {
  it('follows the toggles’ group in the header, after the workspace menu, and before examples', () => {
    const page = readRelative('../../index.html')
    const at = (id: string): number => page.indexOf(`id="${id}"`)
    const order = ['workspace', 'workspace-menu', 'views-shown', 'hidden-views', 'hidden-views-menu', 'examples']
    for (const id of order) expect(page.split(`id="${id}"`).length - 1, `#${id} once`).toBe(1)
    expect([...order].sort((a, b) => at(a) - at(b))).toEqual(order)
    const group = /<div id="views-shown"[^>]*>([\s\S]*?)<\/div>/.exec(page)?.[1] ?? ''
    expect(group, 'hidden ▾ is outside the group that moves').not.toContain('hidden-views')
  })
})
