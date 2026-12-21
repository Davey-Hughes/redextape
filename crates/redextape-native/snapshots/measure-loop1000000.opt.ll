;; measure-loop1000000
;; source:
;;   let mut i = 0; let mut acc = 0; while i < 1000000 { acc = acc + i; i = i + 1; } acc
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define range(i64 0, 499999500001) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  br label %i6

i2:                                               ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
  %1 = add nuw nsw i64 %r0.015, 1
  %exitcond = icmp eq i64 %1, 1000000
  br i1 %exitcond, label %common.ret, label %i6

i6:                                               ; preds = %prologue, %i2
  %r1.016 = phi i64 [ 0, %prologue ], [ %res, %i2 ]
  %r0.015 = phi i64 [ 0, %prologue ], [ %1, %i2 ]
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.016, i64 %r0.015)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont8

common.ret:                                       ; preds = %i2, %cont8, %trap
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %cont8 ], [ 499999500000, %i2 ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i6
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %i6
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i2, label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== O2 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define range(i64 0, 499999500001) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  br label %i6

i2:                                               ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
  %addo415 = add nuw nsw i64 %r0.016, 1
  %exitcond = icmp eq i64 %addo415, 1000000
  br i1 %exitcond, label %common.ret, label %i6

i6:                                               ; preds = %prologue, %i2
  %r1.017 = phi i64 [ 0, %prologue ], [ %res, %i2 ]
  %r0.016 = phi i64 [ 0, %prologue ], [ %addo415, %i2 ]
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.017, i64 %r0.016)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont8

common.ret:                                       ; preds = %i2, %cont8, %trap
  %common.ret.op = phi i64 [ 0, %trap ], [ 499999500000, %i2 ], [ 0, %cont8 ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i6
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %i6
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i2, label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define range(i64 0, 499999500001) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  br label %i6

i2:                                               ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
  %addo415 = add nuw nsw i64 %r0.016, 1
  %exitcond = icmp eq i64 %addo415, 1000000
  br i1 %exitcond, label %common.ret, label %i6

i6:                                               ; preds = %prologue, %i2
  %r1.017 = phi i64 [ 0, %prologue ], [ %res, %i2 ]
  %r0.016 = phi i64 [ 0, %prologue ], [ %addo415, %i2 ]
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.017, i64 %r0.016)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont8

common.ret:                                       ; preds = %i2, %cont8, %trap
  %common.ret.op = phi i64 [ 0, %trap ], [ 499999500000, %i2 ], [ 0, %cont8 ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i6
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %i6
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i2, label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define range(i64 0, 499999500001) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  br label %i6

i2:                                               ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
  %addo415 = add nuw nsw i64 %r0.016, 1
  %exitcond = icmp eq i64 %addo415, 1000000
  br i1 %exitcond, label %common.ret, label %i6

i6:                                               ; preds = %prologue, %i2
  %r1.017 = phi i64 [ 0, %prologue ], [ %res, %i2 ]
  %r0.016 = phi i64 [ 0, %prologue ], [ %addo415, %i2 ]
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.017, i64 %r0.016)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont8

common.ret:                                       ; preds = %i2, %cont8, %trap
  %common.ret.op = phi i64 [ 0, %trap ], [ 499999500000, %i2 ], [ 0, %cont8 ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i6
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %i6
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i2, label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { optsize }
;; ==== Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define range(i64 0, 499999500001) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  br label %i2

i2:                                               ; preds = %cont8, %prologue
  %r0.0 = phi i64 [ 0, %prologue ], [ %addo415, %cont8 ]
  %r1.0 = phi i64 [ 0, %prologue ], [ %res, %cont8 ]
  %exitcond = icmp eq i64 %r0.0, 1000000
  br i1 %exitcond, label %common.ret, label %i6

i6:                                               ; preds = %i2
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.0, i64 %r0.0)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont8

common.ret:                                       ; preds = %i2, %cont8, %trap
  %common.ret.op = phi i64 [ 0, %trap ], [ 499999500000, %i2 ], [ 0, %cont8 ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i6
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont8:                                            ; preds = %i6
  %res = extractvalue { i64, i1 } %addo, 0
  %addo415 = add nuw nsw i64 %r0.0, 1
  %guard = tail call i64 @rt_tick(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %i2, label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
