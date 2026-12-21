;; example-is-even
;; source:
;;   fn is_even(n) {
;;       if n == 0 {
;;           true
;;       } else {
;;           is_odd(n - 1)
;;       }
;;   }
;;
;;   fn is_odd(n) {
;;       if n == 0 {
;;           false
;;       } else {
;;           is_even(n - 1)
;;       }
;;   }
;;
;;   is_even(6)
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @is_even.0(ptr %0, i64 6)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc range(i64 0, 2) i64 @is_even.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %is_odd.1.exit, %prologue, %trap, %cont
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %cont ], [ %common.ret.op.i, %is_odd.1.exit ], [ 1, %prologue ]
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
  br i1 %cmp.not.i, label %is_odd.1.exit, label %i21.i

i21.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i21.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %is_odd.1.exit

cont.i:                                           ; preds = %i21.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %is_odd.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @is_even.0(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %is_odd.1.exit

is_odd.1.exit:                                    ; preds = %cont3, %trap.i, %cont.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %trap.i ], [ 0, %cont.i ], [ %call.i, %cont3.i ], [ 0, %cont3 ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
;; ==== O2 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @is_even.0(ptr %0, i64 6)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc range(i64 0, 2) i64 @is_even.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %is_odd.1.exit, %prologue, %trap, %cont
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %cont ], [ %common.ret.op.i, %is_odd.1.exit ], [ 1, %prologue ]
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
  br i1 %cmp.not.i, label %is_odd.1.exit, label %i21.i

i21.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i21.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %is_odd.1.exit

cont.i:                                           ; preds = %i21.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %is_odd.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @is_even.0(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %is_odd.1.exit

is_odd.1.exit:                                    ; preds = %cont3, %trap.i, %cont.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %trap.i ], [ 0, %cont.i ], [ %call.i, %cont3.i ], [ 0, %cont3 ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
;; ==== O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @is_even.0(ptr %0, i64 6)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc range(i64 0, 2) i64 @is_even.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %is_odd.1.exit, %prologue, %trap, %cont
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %cont ], [ %common.ret.op.i, %is_odd.1.exit ], [ 1, %prologue ]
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
  br i1 %cmp.not.i, label %is_odd.1.exit, label %i21.i

i21.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i21.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %is_odd.1.exit

cont.i:                                           ; preds = %i21.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %is_odd.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @is_even.0(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %is_odd.1.exit

is_odd.1.exit:                                    ; preds = %cont3, %trap.i, %cont.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %trap.i ], [ 0, %cont.i ], [ %call.i, %cont3.i ], [ 0, %cont3 ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
;; ==== Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: optsize
define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @is_even.0(ptr %0, i64 6)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc range(i64 0, 2) i64 @is_even.0(ptr %0, i64 %1) unnamed_addr #0 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %is_odd.1.exit, %prologue, %trap, %cont
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %cont ], [ %common.ret.op.i, %is_odd.1.exit ], [ 1, %prologue ]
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
  br i1 %cmp.not.i, label %is_odd.1.exit, label %i21.i

i21.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i21.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %is_odd.1.exit

cont.i:                                           ; preds = %i21.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %is_odd.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @is_even.0(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %is_odd.1.exit

is_odd.1.exit:                                    ; preds = %cont3, %trap.i, %cont.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %trap.i ], [ 0, %cont.i ], [ %call.i, %cont3.i ], [ 0, %cont3 ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #1

attributes #0 = { optsize }
attributes #1 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
;; ==== Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: minsize optsize
define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @is_even.0(ptr %0, i64 6)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc range(i64 0, 2) i64 @is_even.0(ptr %0, i64 %1) unnamed_addr #0 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %is_odd.1.exit, %prologue, %trap, %cont
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %cont ], [ %common.ret.op.i, %is_odd.1.exit ], [ 1, %prologue ]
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
  br i1 %cmp.not.i, label %is_odd.1.exit, label %i21.i

i21.i:                                            ; preds = %cont3
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont.i

trap.i:                                           ; preds = %i21.i
  %trap2.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %is_odd.1.exit

cont.i:                                           ; preds = %i21.i
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont3.i, label %is_odd.1.exit

cont3.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @is_even.0(ptr %0, i64 %res.i), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %is_odd.1.exit

is_odd.1.exit:                                    ; preds = %cont3, %trap.i, %cont.i, %cont3.i
  %common.ret.op.i = phi i64 [ 0, %trap.i ], [ 0, %cont.i ], [ %call.i, %cont3.i ], [ 0, %cont3 ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #1

attributes #0 = { minsize optsize }
attributes #1 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
