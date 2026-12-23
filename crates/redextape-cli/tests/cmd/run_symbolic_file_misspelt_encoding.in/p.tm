version 3
encoding symbolc
reg-tapes 1
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result Nat
tapes rr pairs boxes work stack heap box
start go

state go:
  -> rr := 7, goto done
state done: accept
