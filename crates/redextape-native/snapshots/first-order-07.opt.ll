;; first-order-07
;; source:
;;   let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont6.1, label %common.ret

common.ret:                                       ; preds = %cont6.3, %prologue, %cont6.1, %cont6.2
  %common.ret.op.ph = phi i64 [ 0, %prologue ], [ 0, %cont6.2 ], [ %spec.select, %cont6.3 ], [ 0, %cont6.1 ]
  ret i64 %common.ret.op.ph

cont6.1:                                          ; preds = %prologue
  %guard.1 = tail call i64 @rt_tick(ptr %0)
  %trip.not.1 = icmp eq i64 %guard.1, 0
  br i1 %trip.not.1, label %cont6.2, label %common.ret

cont6.2:                                          ; preds = %cont6.1
  %guard.2 = tail call i64 @rt_tick(ptr %0)
  %trip.not.2 = icmp eq i64 %guard.2, 0
  br i1 %trip.not.2, label %cont6.3, label %common.ret

cont6.3:                                          ; preds = %cont6.2
  %guard.3 = tail call i64 @rt_tick(ptr %0)
  %trip.not.3 = icmp eq i64 %guard.3, 0
  %spec.select = select i1 %trip.not.3, i64 4, i64 0
  br label %common.ret
}
;; ==== O2 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr {
cont6:
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont6.1, label %common.ret

common.ret:                                       ; preds = %cont6.3, %cont6, %cont6.1, %cont6.2
  %common.ret.op.ph = phi i64 [ 0, %cont6 ], [ 0, %cont6.2 ], [ %spec.select, %cont6.3 ], [ 0, %cont6.1 ]
  ret i64 %common.ret.op.ph

cont6.1:                                          ; preds = %cont6
  %guard.1 = tail call i64 @rt_tick(ptr %0)
  %trip.not.1 = icmp eq i64 %guard.1, 0
  br i1 %trip.not.1, label %cont6.2, label %common.ret

cont6.2:                                          ; preds = %cont6.1
  %guard.2 = tail call i64 @rt_tick(ptr %0)
  %trip.not.2 = icmp eq i64 %guard.2, 0
  br i1 %trip.not.2, label %cont6.3, label %common.ret

cont6.3:                                          ; preds = %cont6.2
  %guard.3 = tail call i64 @rt_tick(ptr %0)
  %trip.not.3 = icmp eq i64 %guard.3, 0
  %spec.select = select i1 %trip.not.3, i64 4, i64 0
  br label %common.ret
}
;; ==== O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr {
cont6:
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont6.1, label %common.ret

common.ret:                                       ; preds = %cont6.3, %cont6, %cont6.1, %cont6.2
  %common.ret.op.ph = phi i64 [ 0, %cont6 ], [ 0, %cont6.2 ], [ %spec.select, %cont6.3 ], [ 0, %cont6.1 ]
  ret i64 %common.ret.op.ph

cont6.1:                                          ; preds = %cont6
  %guard.1 = tail call i64 @rt_tick(ptr %0)
  %trip.not.1 = icmp eq i64 %guard.1, 0
  br i1 %trip.not.1, label %cont6.2, label %common.ret

cont6.2:                                          ; preds = %cont6.1
  %guard.2 = tail call i64 @rt_tick(ptr %0)
  %trip.not.2 = icmp eq i64 %guard.2, 0
  br i1 %trip.not.2, label %cont6.3, label %common.ret

cont6.3:                                          ; preds = %cont6.2
  %guard.3 = tail call i64 @rt_tick(ptr %0)
  %trip.not.3 = icmp eq i64 %guard.3, 0
  %spec.select = select i1 %trip.not.3, i64 4, i64 0
  br label %common.ret
}
;; ==== Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

; Function Attrs: optsize
define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  br label %cont6

i2:                                               ; preds = %cont6
  %1 = add nuw nsw i64 %r1.012, 1
  %exitcond = icmp eq i64 %1, 4
  br i1 %exitcond, label %common.ret, label %cont6

common.ret:                                       ; preds = %i2, %cont6
  %common.ret.op.ph = phi i64 [ 0, %cont6 ], [ 4, %i2 ]
  ret i64 %common.ret.op.ph

cont6:                                            ; preds = %prologue, %i2
  %r1.012 = phi i64 [ 0, %prologue ], [ %1, %i2 ]
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i2, label %common.ret
}

attributes #0 = { optsize }
;; ==== Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

; Function Attrs: minsize optsize
define range(i64 0, 5) i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  br label %i2

i2:                                               ; preds = %cont6, %prologue
  %r1.0 = phi i64 [ 0, %prologue ], [ %1, %cont6 ]
  %exitcond = icmp eq i64 %r1.0, 4
  br i1 %exitcond, label %common.ret, label %cont6

common.ret:                                       ; preds = %i2, %cont6
  %common.ret.op.ph = phi i64 [ 0, %cont6 ], [ 4, %i2 ]
  ret i64 %common.ret.op.ph

cont6:                                            ; preds = %i2
  %1 = add nuw nsw i64 %r1.0, 1
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i2, label %common.ret
}

attributes #0 = { minsize optsize }
