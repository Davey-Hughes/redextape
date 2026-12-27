import { EditorState } from '@codemirror/state'
import { describe, expect, it } from 'vitest'
import {
  declineMark,
  focusIsDrawn,
  focusMark,
  formatEdit,
  linkMark,
  setDecline,
  setFocus,
  setLink,
} from '../../src/highlight'

/**
 * `declineMark` converts a byte offset to UTF-16 with `spans.ts`'s `byteIndexAt`, as `decorationRanges`
 * does, and `spans.test.ts` reaches `byteIndexAt` only through `decorationRanges`, so nothing there
 * checks `declineMark`'s own use of it. `EditorState` needs no DOM, so that use is checked here the
 * same way `decorationRanges` is checked in `spans.test.ts`, without a browser.
 */
describe('declineMark', () => {
  it('marks the non-ASCII character a decline span names, not the byte-shifted one', () => {
    // 'λf. λx. f x' — see `spans.test.ts`'s comment on its real λ-printer span set for the byte/UTF-16
    // breakdown. Byte offsets 5..7 are the SECOND 'λ', two bytes long; its UTF-16 index is 4, one code
    // unit — the first 'λ' shifts every following byte offset by one without moving the UTF-16 index
    // at all, so an unconverted reader would mark the wrong character.
    const text = 'λf. λx. f x'
    let state = EditorState.create({ doc: text, extensions: [declineMark] })
    state = state.update({ effects: setDecline.of({ start: 5, end: 7 }) }).state

    const ranges: { from: number; to: number }[] = []
    state.field(declineMark).between(0, text.length, (from, to) => {
      ranges.push({ from, to })
    })

    expect(ranges).toEqual([{ from: 4, to: 5 }])
    expect(text.slice(4, 5)).toBe('λ')
  })
})

/**
 * `linkMark` SHARES `declineMark`'s CONVERSION CODE VERBATIM, and shares no test with it — over a
 * pure-ASCII program, a regression that dropped the `byteToIndex`/`byteIndexAt` call entirely would
 * still pass. This is the case that would catch it, and the second checks the one place `linkMark`
 * behaves DIFFERENTLY from `declineMark`: clearing outright on a document change rather than mapping
 * through it (the comment inside `linkMark` in `highlight.ts` explains why).
 */
describe('linkMark', () => {
  it('marks the non-ASCII character a link span names, not the byte-shifted one', () => {
    // Same text and byte/UTF-16 breakdown as the `declineMark` case above: byte offsets 5..7 are the
    // second 'λ', whose UTF-16 index is 4.
    const text = 'λf. λx. f x'
    let state = EditorState.create({ doc: text, extensions: [linkMark] })
    state = state.update({ effects: setLink.of({ start: 5, end: 7 }) }).state

    const ranges: { from: number; to: number }[] = []
    state.field(linkMark).between(0, text.length, (from, to) => {
      ranges.push({ from, to })
    })

    expect(ranges).toEqual([{ from: 4, to: 5 }])
    expect(text.slice(4, 5)).toBe('λ')
  })

  it('clears on a document change rather than mapping through it, unlike declineMark', () => {
    const text = 'let x = 1'
    let state = EditorState.create({ doc: text, extensions: [linkMark] })
    state = state.update({ effects: setLink.of({ start: 4, end: 5 }) }).state
    expect(state.field(linkMark).size).toBeGreaterThan(0)

    state = state.update({ changes: { from: 0, to: 0, insert: ' ' } }).state
    expect(state.field(linkMark).size).toBe(0)
  })
})

/**
 * A format's answer may replace the whole document by the same text (`lsp-text.ts`'s `applyEdits`). The program is
 * then the one on screen, which `main.ts`'s update listener does not compile again, so nothing would put a dropped
 * mark back.
 */
describe('an edit that replaces the document with the same text', () => {
  const text = 'let x = 1;\nx + 2\n'
  const span = { start: 4, end: 5 }
  const marked = (state: EditorState) => ({
    decline: state.field(declineMark).size,
    link: state.field(linkMark).size,
    focus: state.field(focusMark).size,
  })
  const start = () =>
    EditorState.create({ doc: text, extensions: [declineMark, linkMark, focusMark] }).update({
      effects: [setDecline.of(span), setLink.of(span), setFocus.of({ span, claim: 'exact' })],
    }).state

  const format = formatEdit.of(true)

  it('keeps all three marks when it is a format’s', () => {
    const state = start().update({ changes: { from: 0, to: text.length, insert: text }, annotations: format })
    expect(state.docChanged, 'precondition: the edit is one CodeMirror reports as a change').toBe(true)
    expect(marked(state.state)).toEqual({ decline: 1, link: 1, focus: 1 })
  })

  it('still drops them when the text a format puts in differs', () => {
    const changes = { from: 0, to: text.length, insert: `${text} ` }
    expect(marked(start().update({ changes, annotations: format }).state)).toEqual({ decline: 0, link: 0, focus: 0 })
  })

  // ANY OTHER EDIT OF THE SAME TEXT IS AN EDIT: `main.ts` compiles after it, and the marks go as they always did.
  it('still drops them when the edit is not a format’s', () => {
    const state = start().update({ changes: { from: 0, to: text.length, insert: text } }).state
    expect(marked(state)).toEqual({ decline: 0, link: 0, focus: 0 })
  })
})

/**
 * `draw.ts` draws at every frame of a run and asks `focusIsDrawn` before it dispatches a `setFocus`, so the answer
 * must be yes only while the mark stands as that focus would draw it.
 */
describe('focusIsDrawn', () => {
  const text = 'let x = 1;\nx + 2\n'
  const focus = { span: { start: 4, end: 5 }, claim: 'exact' } as const
  const fresh = () => EditorState.create({ doc: text, extensions: [focusMark] })
  const focused = () => fresh().update({ effects: setFocus.of(focus) }).state

  it('is so for no focus in an editor that has drawn none, and for the focus last set', () => {
    expect(focusIsDrawn(fresh(), null)).toBe(true)
    expect(focusIsDrawn(fresh(), focus)).toBe(false)
    expect(focusIsDrawn(focused(), { span: { start: 4, end: 5 }, claim: 'exact' })).toBe(true)
    expect(focusIsDrawn(focused(), null)).toBe(false)
  })

  it('is not so for another span or another claim', () => {
    expect(focusIsDrawn(focused(), { span: { start: 4, end: 6 }, claim: 'exact' })).toBe(false)
    expect(focusIsDrawn(focused(), { span: { start: 3, end: 5 }, claim: 'exact' })).toBe(false)
    expect(focusIsDrawn(focused(), { ...focus, claim: 'within' })).toBe(false)
    expect(focusIsDrawn(focused(), { ...focus, claim: 'coincident' })).toBe(false)
  })

  it('is not so once an edit has cleared the mark, so the same span is marked again in the new text', () => {
    const edited = focused().update({ changes: { from: 0, to: 0, insert: ' ' } }).state
    expect(edited.field(focusMark).size, 'precondition: the edit cleared the mark').toBe(0)
    expect(focusIsDrawn(edited, focus)).toBe(false)
    expect(focusIsDrawn(edited, null)).toBe(true)
  })

  it('is still so after a format that replaces the text with itself, which keeps the mark', () => {
    const changes = { from: 0, to: text.length, insert: text }
    const same = focused().update({ changes, annotations: formatEdit.of(true) }).state
    expect(same.field(focusMark).size).toBe(1)
    expect(focusIsDrawn(same, focus)).toBe(true)
  })

  it('is never so in an editor without the mark, whose every focus is dispatched', () => {
    expect(focusIsDrawn(EditorState.create({ doc: text }), null)).toBe(false)
  })
})
