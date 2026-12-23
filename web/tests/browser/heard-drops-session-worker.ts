import { compileCore } from '../../../pkg/redextape_wasm.js'
import { BlinkPool, type BlinkRawModule } from '../../src/asm-exec'
import type { LegKey } from '../../src/flag-keys'
import type { RunReply, RunRequest } from '../../src/protocol'
import { useCompile } from '../../src/session-compile'
import '../../src/session-worker'

/** What this worker posts as its session drops the wasm leg under `key`, which no reply of the product's shows. */
export type WasmDrop = { readonly kind: 'wasm-drop'; readonly key: LegKey }

/**
 * What this worker posts as its pool gives a Blink module out, which no reply of the product's shows either. `module`
 * numbers the modules from 0 as each is first given out, so a number said twice is one module, returned in between.
 */
export type BlinkTaken = { readonly kind: 'blink-taken'; readonly module: number }

/**
 * The requests this worker takes as soon as a key's first `frames` reply has gone out, by that key: the page names them
 * in the worker's `name`. **THEY LAND AT THAT CHUNK WHATEVER THE PAGE IS DOING**, where a request the page posts as it
 * hears the reply races the chunks recorded meanwhile.
 */
export type Cues = Readonly<Record<LegKey, readonly RunRequest[]>>

const cues = new Map(Object.entries(JSON.parse(self.name) as Cues))
const post = self.postMessage.bind(self) as (...args: readonly unknown[]) => void
self.postMessage = (reply: RunReply | WasmDrop | BlinkTaken, ...rest: readonly unknown[]) => {
  post(reply, ...rest)
  if (reply.kind !== 'frames') return
  const requests = cues.get(reply.key) ?? []
  cues.delete(reply.key)
  // ONCE THE CHUNK IS OVER, as a message is taken: the reply is posted from inside it.
  queueMicrotask(() => {
    for (const data of requests) self.dispatchEvent(new MessageEvent('message', { data }))
  })
}

const { acquire } = BlinkPool.prototype
const modules: BlinkRawModule[] = []
BlinkPool.prototype.acquire = async function (factory) {
  const mod = await acquire.call(this, factory)
  if (!modules.includes(mod)) modules.push(mod)
  self.postMessage({ kind: 'blink-taken', module: modules.indexOf(mod) } satisfies BlinkTaken)
  return mod
}

useCompile((src, language, currying) => {
  const compiled = compileCore(src, language, currying)
  const { session } = compiled
  if (session === null) return compiled
  for (const name of ['dropRxm', 'dropTm'] as const) {
    const drop = session[name].bind(session)
    session[name] = (key: LegKey) => {
      drop(key)
      self.postMessage({ kind: 'wasm-drop', key } satisfies WasmDrop)
    }
  }
  return compiled
})
