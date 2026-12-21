;; first-order-31
;; source:
;;   fn s0(n){ if n == 0 { 0 } else { 1 + s1(n - 1) } } fn s1(n){ if n == 0 { 0 } else { 2 + s2(n - 1) } } fn s2(n){ if n == 0 { 0 } else { 4 + s0(n - 1) } } s0(4)
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 4)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @s0.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %cmp.not.i = icmp eq i64 %res, 0
  br i1 %cmp.not.i, label %s1.1.exit, label %i24.i

i24.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i24.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont.i:                                           ; preds = %i24.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %s1.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @s2.2(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call.i, i64 2)
  %ovf6.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf6.i, label %trap7.i, label %cont8.i

trap7.i:                                          ; preds = %cont3.i
  %trap9.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont8.i:                                          ; preds = %cont3.i
  %res5.i = extractvalue { i64, i1 } %addo.i, 0
  %2 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res5.i, i64 1)
  br label %s1.1.exit

s1.1.exit:                                        ; preds = %cont3, %trap.i, %cont.i, %trap7.i, %cont8.i
  %common.ret.op.i = phi { i64, i1 } [ { i64 1, i1 false }, %trap.i ], [ { i64 1, i1 false }, %trap7.i ], [ { i64 1, i1 false }, %cont.i ], [ %2, %cont8.i ], [ { i64 1, i1 false }, %cont3 ]
  tail call void @rt_leave(ptr %0)
  %ovf6 = extractvalue { i64, i1 } %common.ret.op.i, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %s1.1.exit
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %s1.1.exit
  %res5 = extractvalue { i64, i1 } %common.ret.op.i, 0
  br label %common.ret
}

define private fastcc i64 @s2.2(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i40

i40:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i40
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i40
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 4)
  %ovf6 = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %cont3
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %cont3
  %res5 = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
;; ==== O2 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define range(i64 -9223372036854775801, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 4)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc range(i64 -9223372036854775801, -9223372036854775808) i64 @s0.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %cmp.not.i = icmp eq i64 %res, 0
  br i1 %cmp.not.i, label %s1.1.exit, label %i24.i

i24.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i24.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont.i:                                           ; preds = %i24.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %s1.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @s2.2(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call.i, i64 2)
  %ovf6.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf6.i, label %trap7.i, label %cont8.i

trap7.i:                                          ; preds = %cont3.i
  %trap9.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont8.i:                                          ; preds = %cont3.i
  %res5.i = extractvalue { i64, i1 } %addo.i, 0
  %2 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res5.i, i64 1)
  br label %s1.1.exit

s1.1.exit:                                        ; preds = %cont3, %trap.i, %cont.i, %trap7.i, %cont8.i
  %common.ret.op.i = phi { i64, i1 } [ { i64 1, i1 false }, %trap.i ], [ { i64 1, i1 false }, %trap7.i ], [ { i64 1, i1 false }, %cont.i ], [ %2, %cont8.i ], [ { i64 1, i1 false }, %cont3 ]
  tail call void @rt_leave(ptr %0)
  %ovf6 = extractvalue { i64, i1 } %common.ret.op.i, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %s1.1.exit
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %s1.1.exit
  %res5 = extractvalue { i64, i1 } %common.ret.op.i, 0
  br label %common.ret
}

define private fastcc range(i64 -9223372036854775804, -9223372036854775808) i64 @s2.2(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i40

i40:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i40
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i40
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 4)
  %ovf6 = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %cont3
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %cont3
  %res5 = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
;; ==== O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define range(i64 -9223372036854775801, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 4)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc range(i64 -9223372036854775801, -9223372036854775808) i64 @s0.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %cmp.not.i = icmp eq i64 %res, 0
  br i1 %cmp.not.i, label %s1.1.exit, label %i24.i

i24.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i24.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont.i:                                           ; preds = %i24.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %s1.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @s2.2(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call.i, i64 2)
  %ovf6.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf6.i, label %trap7.i, label %cont8.i

trap7.i:                                          ; preds = %cont3.i
  %trap9.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont8.i:                                          ; preds = %cont3.i
  %res5.i = extractvalue { i64, i1 } %addo.i, 0
  %2 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res5.i, i64 1)
  br label %s1.1.exit

s1.1.exit:                                        ; preds = %cont3, %trap.i, %cont.i, %trap7.i, %cont8.i
  %common.ret.op.i = phi { i64, i1 } [ { i64 1, i1 false }, %trap.i ], [ { i64 1, i1 false }, %trap7.i ], [ { i64 1, i1 false }, %cont.i ], [ %2, %cont8.i ], [ { i64 1, i1 false }, %cont3 ]
  tail call void @rt_leave(ptr %0)
  %ovf6 = extractvalue { i64, i1 } %common.ret.op.i, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %s1.1.exit
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %s1.1.exit
  %res5 = extractvalue { i64, i1 } %common.ret.op.i, 0
  br label %common.ret
}

define private fastcc range(i64 -9223372036854775804, -9223372036854775808) i64 @s2.2(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i40

i40:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i40
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i40
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 4)
  %ovf6 = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %cont3
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %cont3
  %res5 = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
;; ==== Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define range(i64 -9223372036854775801, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 4)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc range(i64 -9223372036854775801, -9223372036854775808) i64 @s0.0(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %cmp.not.i = icmp eq i64 %res, 0
  br i1 %cmp.not.i, label %s1.1.exit, label %i24.i

i24.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i24.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont.i:                                           ; preds = %i24.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %s1.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @s2.2(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call.i, i64 2)
  %ovf6.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf6.i, label %trap7.i, label %cont8.i

trap7.i:                                          ; preds = %cont3.i
  %trap9.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont8.i:                                          ; preds = %cont3.i
  %res5.i = extractvalue { i64, i1 } %addo.i, 0
  %2 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res5.i, i64 1)
  br label %s1.1.exit

s1.1.exit:                                        ; preds = %cont3, %trap.i, %cont.i, %trap7.i, %cont8.i
  %common.ret.op.i = phi { i64, i1 } [ { i64 1, i1 false }, %trap.i ], [ { i64 1, i1 false }, %trap7.i ], [ { i64 1, i1 false }, %cont.i ], [ %2, %cont8.i ], [ { i64 1, i1 false }, %cont3 ]
  tail call void @rt_leave(ptr %0)
  %ovf6 = extractvalue { i64, i1 } %common.ret.op.i, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %s1.1.exit
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %s1.1.exit
  %res5 = extractvalue { i64, i1 } %common.ret.op.i, 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc range(i64 -9223372036854775804, -9223372036854775808) i64 @s2.2(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i40

i40:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i40
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i40
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 4)
  %ovf6 = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %cont3
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %cont3
  %res5 = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { optsize }

!0 = distinct !{null}
;; ==== Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define range(i64 -9223372036854775801, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @s0.0(ptr %0, i64 4)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc range(i64 -9223372036854775801, -9223372036854775808) i64 @s0.0(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont8, %prologue, %trap, %cont, %trap7
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap7 ], [ 0, %cont ], [ %res5, %cont8 ], [ 0, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %cmp.not.i = icmp eq i64 %res, 0
  br i1 %cmp.not.i, label %s1.1.exit, label %i24.i

i24.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i24.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont.i:                                           ; preds = %i24.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %s1.1.exit

cont3.i:                                          ; preds = %cont.i
  %cmp.not.i14 = icmp eq i64 %res.i, 0
  br i1 %cmp.not.i14, label %s2.2.exit, label %i40.i

i40.i:                                            ; preds = %cont3.i
  %subo.i15 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res.i, i64 -1)
  %res.i16 = extractvalue { i64, i1 } %subo.i15, 0
  %ovf.i17 = extractvalue { i64, i1 } %subo.i15, 1
  br i1 %ovf.i17, label %trap.i30, label %cont.i18

trap.i30:                                         ; preds = %i40.i
  %trap2.i31 = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !1
  br label %s2.2.exit

cont.i18:                                         ; preds = %i40.i
  %guard.i19 = tail call i64 @rt_enter(ptr %0), !inline_history !1
  %trip.not.i20 = icmp eq i64 %guard.i19, 0
  br i1 %trip.not.i20, label %cont3.i22, label %s2.2.exit

cont3.i22:                                        ; preds = %cont.i18
  %call.i23 = tail call fastcc i64 @s0.0(ptr %0, i64 %res.i16), !inline_history !1
  tail call void @rt_leave(ptr %0), !inline_history !1
  %addo.i24 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call.i23, i64 4)
  %ovf6.i25 = extractvalue { i64, i1 } %addo.i24, 1
  br i1 %ovf6.i25, label %trap7.i28, label %cont8.i26

trap7.i28:                                        ; preds = %cont3.i22
  %trap9.i29 = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !1
  br label %s2.2.exit

cont8.i26:                                        ; preds = %cont3.i22
  %res5.i27 = extractvalue { i64, i1 } %addo.i24, 0
  %2 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res5.i27, i64 2)
  br label %s2.2.exit

s2.2.exit:                                        ; preds = %cont3.i, %trap.i30, %cont.i18, %trap7.i28, %cont8.i26
  %common.ret.op.i21 = phi { i64, i1 } [ { i64 2, i1 false }, %trap.i30 ], [ { i64 2, i1 false }, %trap7.i28 ], [ { i64 2, i1 false }, %cont.i18 ], [ %2, %cont8.i26 ], [ { i64 2, i1 false }, %cont3.i ]
  tail call void @rt_leave(ptr %0), !inline_history !0
  %ovf6.i = extractvalue { i64, i1 } %common.ret.op.i21, 1
  br i1 %ovf6.i, label %trap7.i, label %cont8.i

trap7.i:                                          ; preds = %s2.2.exit
  %trap9.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %s1.1.exit

cont8.i:                                          ; preds = %s2.2.exit
  %res5.i = extractvalue { i64, i1 } %common.ret.op.i21, 0
  %3 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res5.i, i64 1)
  br label %s1.1.exit

s1.1.exit:                                        ; preds = %cont3, %trap.i, %cont.i, %trap7.i, %cont8.i
  %common.ret.op.i = phi { i64, i1 } [ { i64 1, i1 false }, %trap.i ], [ { i64 1, i1 false }, %trap7.i ], [ { i64 1, i1 false }, %cont.i ], [ %3, %cont8.i ], [ { i64 1, i1 false }, %cont3 ]
  tail call void @rt_leave(ptr %0)
  %ovf6 = extractvalue { i64, i1 } %common.ret.op.i, 1
  br i1 %ovf6, label %trap7, label %cont8

trap7:                                            ; preds = %s1.1.exit
  %trap9 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %s1.1.exit
  %res5 = extractvalue { i64, i1 } %common.ret.op.i, 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }

!0 = distinct !{null}
!1 = distinct !{null, null}
