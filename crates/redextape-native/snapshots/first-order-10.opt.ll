;; first-order-10
;; source:
;;   fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(4)
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %count_down.0.exit
  %common.ret.op = phi i64 [ %common.ret.op.ph.i, %count_down.0.exit ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont6.1.i, label %count_down.0.exit

cont6.1.i:                                        ; preds = %cont
  %guard.1.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.1.i = icmp eq i64 %guard.1.i, 0
  br i1 %trip.not.1.i, label %cont6.2.i, label %count_down.0.exit

cont6.2.i:                                        ; preds = %cont6.1.i
  %guard.2.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.2.i = icmp eq i64 %guard.2.i, 0
  br i1 %trip.not.2.i, label %cont6.3.i, label %count_down.0.exit

cont6.3.i:                                        ; preds = %cont6.2.i
  %guard.3.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.3.i = icmp eq i64 %guard.3.i, 0
  %spec.select.i = select i1 %trip.not.3.i, i64 4, i64 0
  br label %count_down.0.exit

count_down.0.exit:                                ; preds = %cont, %cont6.1.i, %cont6.2.i, %cont6.3.i
  %common.ret.op.ph.i = phi i64 [ 0, %cont ], [ 0, %cont6.2.i ], [ %spec.select.i, %cont6.3.i ], [ 0, %cont6.1.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}
;; ==== O2 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %count_down.0.exit
  %common.ret.op = phi i64 [ %common.ret.op.ph.i, %count_down.0.exit ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont6.1.i, label %count_down.0.exit

cont6.1.i:                                        ; preds = %cont
  %guard.1.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.1.i = icmp eq i64 %guard.1.i, 0
  br i1 %trip.not.1.i, label %cont6.2.i, label %count_down.0.exit

cont6.2.i:                                        ; preds = %cont6.1.i
  %guard.2.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.2.i = icmp eq i64 %guard.2.i, 0
  br i1 %trip.not.2.i, label %cont6.3.i, label %count_down.0.exit

cont6.3.i:                                        ; preds = %cont6.2.i
  %guard.3.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.3.i = icmp eq i64 %guard.3.i, 0
  %spec.select.i = select i1 %trip.not.3.i, i64 4, i64 0
  br label %count_down.0.exit

count_down.0.exit:                                ; preds = %cont, %cont6.1.i, %cont6.2.i, %cont6.3.i
  %common.ret.op.ph.i = phi i64 [ 0, %cont ], [ 0, %cont6.2.i ], [ %spec.select.i, %cont6.3.i ], [ 0, %cont6.1.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}
;; ==== O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %count_down.0.exit
  %common.ret.op = phi i64 [ %common.ret.op.ph.i, %count_down.0.exit ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont6.1.i, label %count_down.0.exit

cont6.1.i:                                        ; preds = %cont
  %guard.1.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.1.i = icmp eq i64 %guard.1.i, 0
  br i1 %trip.not.1.i, label %cont6.2.i, label %count_down.0.exit

cont6.2.i:                                        ; preds = %cont6.1.i
  %guard.2.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.2.i = icmp eq i64 %guard.2.i, 0
  br i1 %trip.not.2.i, label %cont6.3.i, label %count_down.0.exit

cont6.3.i:                                        ; preds = %cont6.2.i
  %guard.3.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.3.i = icmp eq i64 %guard.3.i, 0
  %spec.select.i = select i1 %trip.not.3.i, i64 4, i64 0
  br label %count_down.0.exit

count_down.0.exit:                                ; preds = %cont, %cont6.1.i, %cont6.2.i, %cont6.3.i
  %common.ret.op.ph.i = phi i64 [ 0, %cont ], [ 0, %cont6.2.i ], [ %spec.select.i, %cont6.3.i ], [ 0, %cont6.1.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}
;; ==== Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

; Function Attrs: optsize
define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont6.i, label %common.ret

common.ret:                                       ; preds = %prologue, %count_down.0.exit
  %common.ret.op = phi i64 [ %common.ret.op.ph.i, %count_down.0.exit ], [ 0, %prologue ]
  ret i64 %common.ret.op

i3.i:                                             ; preds = %cont6.i
  %1 = add nuw nsw i64 %r1.0.i1, 1
  %exitcond.i = icmp eq i64 %1, 4
  br i1 %exitcond.i, label %count_down.0.exit, label %cont6.i

cont6.i:                                          ; preds = %prologue, %i3.i
  %r1.0.i1 = phi i64 [ %1, %i3.i ], [ 0, %prologue ]
  %guard.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %i3.i, label %count_down.0.exit

count_down.0.exit:                                ; preds = %i3.i, %cont6.i
  %common.ret.op.ph.i = phi i64 [ 0, %cont6.i ], [ 4, %i3.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { optsize }
;; ==== Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

; Function Attrs: minsize optsize
define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i3.i, label %common.ret

common.ret:                                       ; preds = %prologue, %count_down.0.exit
  %common.ret.op = phi i64 [ %common.ret.op.ph.i, %count_down.0.exit ], [ 0, %prologue ]
  ret i64 %common.ret.op

i3.i:                                             ; preds = %prologue, %cont6.i
  %r1.0.i = phi i64 [ %1, %cont6.i ], [ 0, %prologue ]
  %exitcond.i = icmp eq i64 %r1.0.i, 4
  br i1 %exitcond.i, label %count_down.0.exit, label %cont6.i

cont6.i:                                          ; preds = %i3.i
  %1 = add nuw nsw i64 %r1.0.i, 1
  %guard.i = tail call i64 @rt_tick(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %i3.i, label %count_down.0.exit

count_down.0.exit:                                ; preds = %i3.i, %cont6.i
  %common.ret.op.ph.i = phi i64 [ 0, %cont6.i ], [ 4, %i3.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { minsize optsize }
