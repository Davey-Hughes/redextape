version 3
encoding symbolic
reg-tapes 3
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result Int
tapes rr r0 r1 pairs boxes work stack heap box
start pc0

state pc0:
  -> r0 := 9223372036854775807, goto pc1
state pc1:
  -> r1 := 1, goto pc2
state pc2:
  -> rr := r0 +i r1, goto pc3
  -> goto overflow
state pc3:
  -> goto halt
state halt: accept
state overflow:
