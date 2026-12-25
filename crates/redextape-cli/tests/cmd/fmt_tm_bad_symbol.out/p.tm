tapes 1
start a

state a:
  [1] -> write [*x], move [R], goto a
  [**] -> write [1], move [S], goto halt
state halt: accept
