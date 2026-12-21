;; example-fact-12
;; source:
;;   fn fact(n) {
;;       if n == 0 {
;;           1
;;       } else {
;;           n * fact(n - 1)
;;       }
;;   }
;;
;;   fact(12)
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 12)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @fact.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont9, %prologue, %trap, %cont, %trap8
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap8 ], [ 0, %cont ], [ %res6, %cont9 ], [ 1, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap3 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %mulo = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %1, i64 %call)
  %ovf7 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf7, label %trap8, label %cont9

trap8:                                            ; preds = %cont4
  %trap10 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont9:                                            ; preds = %cont4
  %res6 = extractvalue { i64, i1 } %mulo, 0
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #1

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== O2 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 12)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @fact.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont9, %prologue, %trap, %cont, %trap8
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap8 ], [ 0, %cont ], [ %res6, %cont9 ], [ 1, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap3 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %mulo = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %1, i64 %call)
  %ovf7 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf7, label %trap8, label %cont9

trap8:                                            ; preds = %cont4
  %trap10 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont9:                                            ; preds = %cont4
  %res6 = extractvalue { i64, i1 } %mulo, 0
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #1

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 12)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @fact.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont9, %prologue, %trap, %cont, %trap8
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap8 ], [ 0, %cont ], [ %res6, %cont9 ], [ 1, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap3 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %mulo = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %1, i64 %call)
  %ovf7 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf7, label %trap8, label %cont9

trap8:                                            ; preds = %cont4
  %trap10 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont9:                                            ; preds = %cont4
  %res6 = extractvalue { i64, i1 } %mulo, 0
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #1

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 12)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @fact.0(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont9, %prologue, %trap, %cont, %trap8
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap8 ], [ 0, %cont ], [ %res6, %cont9 ], [ 1, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap3 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %mulo = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %1, i64 %call)
  %ovf7 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf7, label %trap8, label %cont9

trap8:                                            ; preds = %cont4
  %trap10 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont9:                                            ; preds = %cont4
  %res6 = extractvalue { i64, i1 } %mulo, 0
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #2

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { optsize }
attributes #2 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 12)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @fact.0(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i8

i8:                                               ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

common.ret:                                       ; preds = %cont9, %prologue, %trap, %cont, %trap8
  %common.ret.op = phi i64 [ 0, %trap ], [ 0, %trap8 ], [ 0, %cont ], [ %res6, %cont9 ], [ 1, %prologue ]
  ret i64 %common.ret.op

trap:                                             ; preds = %i8
  %trap3 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont:                                             ; preds = %i8
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @fact.0(ptr %0, i64 %res)
  tail call void @rt_leave(ptr %0)
  %mulo = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %1, i64 %call)
  %ovf7 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf7, label %trap8, label %cont9

trap8:                                            ; preds = %cont4
  %trap10 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont9:                                            ; preds = %cont4
  %res6 = extractvalue { i64, i1 } %mulo, 0
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #2

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
attributes #2 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
