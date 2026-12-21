;; first-order-37
;; source:
;;   fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }
;;   fn add1(x) { x + 1 }
;;   fn ap2(g, a, b) { g(a, b) }
;;   head(map([1, 2], add1)) + head(ap2(map, [5, 6], add1))
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont11, %cont14, %cont18, %cont22, %cont26, %cont30, %cont33, %trap, %cont42
  %common.ret.op = phi i64 [ %res, %cont42 ], [ 0, %trap ], [ 0, %cont33 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont22 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %cont11 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @map.4(ptr %0, i64 %cons1, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %head = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard12 = tail call i64 @rt_faulted(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont11
  %cons15 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 6, i64 0)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont18
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons19)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont22
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %guard31 = tail call i64 @rt_enter(ptr %0)
  %trip32.not = icmp eq i64 %guard31, 0
  br i1 %trip32.not, label %cont33, label %common.ret

cont33:                                           ; preds = %cont30
  %call36 = tail call fastcc i64 @ap2.12(ptr %0, i64 %cons15, i64 %cons23, i64 %cons27)
  tail call void @rt_leave(ptr %0)
  %head38 = tail call i64 @rt_head(ptr %0, i64 %call36)
  %guard39 = tail call i64 @rt_faulted(ptr %0)
  %trip40.not = icmp eq i64 %guard39, 0
  br i1 %trip40.not, label %cont41, label %common.ret

cont41:                                           ; preds = %cont33
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %head38)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont42

trap:                                             ; preds = %cont41
  %trap43 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont42:                                           ; preds = %cont41
  %res = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

define private fastcc i64 @map.4(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i24, label %common.ret32

i24:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret32

common.ret32:                                     ; preds = %cont10, %"$apply1.0.exit", %cont, %i24, %prologue, %cont14
  %common.ret32.op = phi i64 [ %spec.select, %cont14 ], [ 0, %prologue ], [ 0, %i24 ], [ 0, %cont ], [ 0, %"$apply1.0.exit" ], [ 0, %cont10 ]
  ret i64 %common.ret32.op

cont:                                             ; preds = %i24
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret32

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 1)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont1.i

i13.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  %spec.select.i = select i1 %trip5.not.i, i64 %head3.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i13.i

trap.i:                                           ; preds = %i8.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont1.i:                                          ; preds = %i8.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i13.i, %trap.i, %cont1.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i13.i ], [ 0, %trap.i ], [ %res.i, %cont1.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret32

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret32

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @map.4(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret32
}

define private fastcc i64 @ap2.12(ptr %0, i64 %1, i64 %2, i64 %3) unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply2.8.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply2.8.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply2.8.exit"

i49.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply2.8.exit"

i55.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  %spec.select.i = select i1 %trip8.not.i, i64 %head6.i, i64 0
  br label %"$apply2.8.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i49.i, label %i55.i

cont3.i:                                          ; preds = %i49.i
  %call.i = tail call fastcc i64 @map.4(ptr %0, i64 %2, i64 %3)
  tail call void @rt_leave(ptr %0)
  br label %"$apply2.8.exit"

"$apply2.8.exit":                                 ; preds = %cont, %i49.i, %i55.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i55.i ], [ 0, %i49.i ], [ %call.i, %cont3.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== O2 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont11, %cont14, %cont18, %cont22, %cont26, %cont30, %cont33, %trap, %cont42
  %common.ret.op = phi i64 [ %res, %cont42 ], [ 0, %trap ], [ 0, %cont33 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont22 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %cont11 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @map.4(ptr %0, i64 %cons1, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %head = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard12 = tail call i64 @rt_faulted(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont11
  %cons15 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 6, i64 0)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont18
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons19)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont22
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %guard31 = tail call i64 @rt_enter(ptr %0)
  %trip32.not = icmp eq i64 %guard31, 0
  br i1 %trip32.not, label %cont33, label %common.ret

cont33:                                           ; preds = %cont30
  %call36 = tail call fastcc i64 @ap2.12(ptr %0, i64 %cons15, i64 %cons23, i64 %cons27)
  tail call void @rt_leave(ptr %0)
  %head38 = tail call i64 @rt_head(ptr %0, i64 %call36)
  %guard39 = tail call i64 @rt_faulted(ptr %0)
  %trip40.not = icmp eq i64 %guard39, 0
  br i1 %trip40.not, label %cont41, label %common.ret

cont41:                                           ; preds = %cont33
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %head38)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont42

trap:                                             ; preds = %cont41
  %trap43 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont42:                                           ; preds = %cont41
  %res = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

define private fastcc i64 @map.4(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i24, label %common.ret

i24:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i24, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i24 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i24
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 1)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont1.i

i13.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  %spec.select.i = select i1 %trip5.not.i, i64 %head3.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i13.i

trap.i:                                           ; preds = %i8.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont1.i:                                          ; preds = %i8.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i13.i, %trap.i, %cont1.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i13.i ], [ 0, %trap.i ], [ %res.i, %cont1.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @map.4(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

define private fastcc i64 @ap2.12(ptr %0, i64 %1, i64 %2, i64 %3) unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply2.8.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply2.8.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply2.8.exit"

i49.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply2.8.exit"

i55.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  %spec.select.i = select i1 %trip8.not.i, i64 %head6.i, i64 0
  br label %"$apply2.8.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i49.i, label %i55.i

cont3.i:                                          ; preds = %i49.i
  %call.i = tail call fastcc i64 @map.4(ptr %0, i64 %2, i64 %3)
  tail call void @rt_leave(ptr %0)
  br label %"$apply2.8.exit"

"$apply2.8.exit":                                 ; preds = %cont, %i49.i, %i55.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i55.i ], [ 0, %i49.i ], [ %call.i, %cont3.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont11, %cont14, %cont18, %cont22, %cont26, %cont30, %cont33, %trap, %cont42
  %common.ret.op = phi i64 [ %res, %cont42 ], [ 0, %trap ], [ 0, %cont33 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont22 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %cont11 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @map.4(ptr %0, i64 %cons1, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %head = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard12 = tail call i64 @rt_faulted(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont11
  %cons15 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 6, i64 0)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont18
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons19)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont22
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %guard31 = tail call i64 @rt_enter(ptr %0)
  %trip32.not = icmp eq i64 %guard31, 0
  br i1 %trip32.not, label %cont33, label %common.ret

cont33:                                           ; preds = %cont30
  %call36 = tail call fastcc i64 @ap2.12(ptr %0, i64 %cons15, i64 %cons23, i64 %cons27)
  tail call void @rt_leave(ptr %0)
  %head38 = tail call i64 @rt_head(ptr %0, i64 %call36)
  %guard39 = tail call i64 @rt_faulted(ptr %0)
  %trip40.not = icmp eq i64 %guard39, 0
  br i1 %trip40.not, label %cont41, label %common.ret

cont41:                                           ; preds = %cont33
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %head38)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont42

trap:                                             ; preds = %cont41
  %trap43 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont42:                                           ; preds = %cont41
  %res = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

define private fastcc i64 @map.4(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i24, label %common.ret

i24:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i24, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i24 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i24
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 1)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont1.i

i13.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  %spec.select.i = select i1 %trip5.not.i, i64 %head3.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i13.i

trap.i:                                           ; preds = %i8.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont1.i:                                          ; preds = %i8.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i13.i, %trap.i, %cont1.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i13.i ], [ 0, %trap.i ], [ %res.i, %cont1.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @map.4(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

define private fastcc i64 @ap2.12(ptr %0, i64 %1, i64 %2, i64 %3) unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply2.8.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply2.8.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply2.8.exit"

i49.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply2.8.exit"

i55.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  %spec.select.i = select i1 %trip8.not.i, i64 %head6.i, i64 0
  br label %"$apply2.8.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i49.i, label %i55.i

cont3.i:                                          ; preds = %i49.i
  %call.i = tail call fastcc i64 @map.4(ptr %0, i64 %2, i64 %3)
  tail call void @rt_leave(ptr %0)
  br label %"$apply2.8.exit"

"$apply2.8.exit":                                 ; preds = %cont, %i49.i, %i55.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i55.i ], [ 0, %i49.i ], [ %call.i, %cont3.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont11, %cont14, %cont18, %cont22, %cont26, %cont30, %cont33, %trap, %cont42
  %common.ret.op = phi i64 [ %res, %cont42 ], [ 0, %trap ], [ 0, %cont33 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont22 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %cont11 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @map.4(ptr %0, i64 %cons1, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %head = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard12 = tail call i64 @rt_faulted(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont11
  %cons15 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 6, i64 0)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont18
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons19)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont22
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %guard31 = tail call i64 @rt_enter(ptr %0)
  %trip32.not = icmp eq i64 %guard31, 0
  br i1 %trip32.not, label %cont33, label %common.ret

cont33:                                           ; preds = %cont30
  %call36 = tail call fastcc i64 @ap2.12(ptr %0, i64 %cons15, i64 %cons23, i64 %cons27)
  tail call void @rt_leave(ptr %0)
  %head38 = tail call i64 @rt_head(ptr %0, i64 %call36)
  %guard39 = tail call i64 @rt_faulted(ptr %0)
  %trip40.not = icmp eq i64 %guard39, 0
  br i1 %trip40.not, label %cont41, label %common.ret

cont41:                                           ; preds = %cont33
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %head38)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont42

trap:                                             ; preds = %cont41
  %trap43 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont42:                                           ; preds = %cont41
  %res = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @map.4(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i24, label %common.ret

i24:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i24, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i24 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i24
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 1)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont1.i

i13.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  %spec.select.i = select i1 %trip5.not.i, i64 %head3.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i13.i

trap.i:                                           ; preds = %i8.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont1.i:                                          ; preds = %i8.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i13.i, %trap.i, %cont1.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i13.i ], [ 0, %trap.i ], [ %res.i, %cont1.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @map.4(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @ap2.12(ptr %0, i64 %1, i64 %2, i64 %3) unnamed_addr #1 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply2.8.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply2.8.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply2.8.exit"

i49.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply2.8.exit"

i55.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  %spec.select.i = select i1 %trip8.not.i, i64 %head6.i, i64 0
  br label %"$apply2.8.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i49.i, label %i55.i

cont3.i:                                          ; preds = %i49.i
  %call.i = tail call fastcc i64 @map.4(ptr %0, i64 %2, i64 %3)
  tail call void @rt_leave(ptr %0)
  br label %"$apply2.8.exit"

"$apply2.8.exit":                                 ; preds = %cont, %i49.i, %i55.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i55.i ], [ 0, %i49.i ], [ %call.i, %cont3.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { optsize }
;; ==== Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont11, %cont14, %cont18, %cont22, %cont26, %cont30, %ap2.12.exit, %trap, %cont42
  %common.ret.op = phi i64 [ %res, %cont42 ], [ 0, %trap ], [ 0, %ap2.12.exit ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont22 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %cont11 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @map.4(ptr %0, i64 %cons1, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %head = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard12 = tail call i64 @rt_faulted(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont11
  %cons15 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 6, i64 0)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont18
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons19)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont22
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %guard31 = tail call i64 @rt_enter(ptr %0)
  %trip32.not = icmp eq i64 %guard31, 0
  br i1 %trip32.not, label %cont33, label %common.ret

cont33:                                           ; preds = %cont30
  %guard.i = tail call i64 @rt_enter(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %ap2.12.exit

cont.i:                                           ; preds = %cont33
  %head.i.i = tail call i64 @rt_head(ptr %0, i64 %cons15)
  %guard.i.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i.i = icmp eq i64 %guard.i.i, 0
  br i1 %trip.not.i.i, label %cont.i.i, label %"$apply2.8.exit.i"

i49.i.i:                                          ; preds = %cont.i.i
  %guard1.i.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i.i = icmp eq i64 %guard1.i.i, 0
  br i1 %trip2.not.i.i, label %cont3.i.i, label %"$apply2.8.exit.i"

i55.i.i:                                          ; preds = %cont.i.i
  %head6.i.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard7.i.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i.i = icmp eq i64 %guard7.i.i, 0
  %spec.select.i.i = select i1 %trip8.not.i.i, i64 %head6.i.i, i64 0
  br label %"$apply2.8.exit.i"

cont.i.i:                                         ; preds = %cont.i
  %cmp.not.i.i = icmp eq i64 %head.i.i, 0
  br i1 %cmp.not.i.i, label %i49.i.i, label %i55.i.i

cont3.i.i:                                        ; preds = %i49.i.i
  %call.i.i = tail call fastcc i64 @map.4(ptr %0, i64 %cons23, i64 %cons27)
  tail call void @rt_leave(ptr %0)
  br label %"$apply2.8.exit.i"

"$apply2.8.exit.i":                               ; preds = %cont3.i.i, %i55.i.i, %i49.i.i, %cont.i
  %common.ret.op.i.i = phi i64 [ 0, %cont.i ], [ %spec.select.i.i, %i55.i.i ], [ 0, %i49.i.i ], [ %call.i.i, %cont3.i.i ]
  tail call void @rt_leave(ptr %0)
  br label %ap2.12.exit

ap2.12.exit:                                      ; preds = %cont33, %"$apply2.8.exit.i"
  %common.ret.op.i = phi i64 [ %common.ret.op.i.i, %"$apply2.8.exit.i" ], [ 0, %cont33 ]
  tail call void @rt_leave(ptr %0)
  %head38 = tail call i64 @rt_head(ptr %0, i64 %common.ret.op.i)
  %guard39 = tail call i64 @rt_faulted(ptr %0)
  %trip40.not = icmp eq i64 %guard39, 0
  br i1 %trip40.not, label %cont41, label %common.ret

cont41:                                           ; preds = %ap2.12.exit
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %head38)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont42

trap:                                             ; preds = %cont41
  %trap43 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont42:                                           ; preds = %cont41
  %res = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @map.4(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i24, label %common.ret

i24:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i24, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i24 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i24
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 1)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont1.i

i13.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  %spec.select.i = select i1 %trip5.not.i, i64 %head3.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i13.i

trap.i:                                           ; preds = %i8.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont1.i:                                          ; preds = %i8.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i13.i, %trap.i, %cont1.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i13.i ], [ 0, %trap.i ], [ %res.i, %cont1.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @map.4(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
