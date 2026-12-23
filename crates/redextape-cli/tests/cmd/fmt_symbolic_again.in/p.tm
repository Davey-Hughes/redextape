; above the version
version 3  ; after the version
; above the encoding
encoding symbolic  ; after the encoding
; above the register tapes
reg-tapes 2  ; after the register tapes
; above the arithmetic
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked  ; after the arithmetic
; above the result
result Shape  ; after the result
; above the enum
enum Shape { Dot, Box(Side) }  ; after the enum
; above the struct
struct Side { len: Nat }  ; after the struct
; above the tapes
tapes r0 shared(rr r1) pairs boxes work stack heap box  ; after the tapes
; above the start
start pc0  ; after the start

; above the state
state pc0:  ; after the state
  ; above the rule
  -> r0 := 0, goto pc1  ; after the rule
state pc1:
  -> move shared R, goto pc1.op
state pc2:
  ; above the guarded rule
  if r0 == 0 -> heap := r0, move heap R, goto pc2.tail  ; after the guarded rule
state pc3:
  -> goto halt
; above the accept state
state halt: accept  ; after the accept state
state pc1.op:
  -> shared := 0, goto pc2
state pc2.tail:
  -> heap := shared, pairs := pairs + 1, move heap R, move shared L, goto pc2.dst
state pc2.dst:
  -> shared := pairs, goto pc3
; the end
