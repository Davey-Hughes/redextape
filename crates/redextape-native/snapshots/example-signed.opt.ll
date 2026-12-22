;; example-signed
;; source:
;;   fn delta(a: Int, b: Int) -> Int {
;;       b - a
;;   }
;;
;;   let steps = [delta(5, 2), delta(1, -3), delta(-4, -2)];
;;   steps.sum()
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
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont10, %cont17, %cont21, %cont25, %cont28
  %common.ret.op = phi i64 [ %call30, %cont28 ], [ 0, %cont25 ], [ 0, %cont21 ], [ 0, %cont17 ], [ 0, %cont10 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  tail call void @rt_leave(ptr %0)
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont3
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont10
  %cons18 = tail call i64 @rt_cons(ptr %0, i64 -4, i64 %cons)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont17
  %cons22 = tail call i64 @rt_cons(ptr %0, i64 -3, i64 %cons18)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont21
  %guard26 = tail call i64 @rt_enter(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont25
  %call30 = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %cons22)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i7, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i7 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %call)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont8
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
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
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont10, %cont17, %cont21, %cont25, %cont28
  %common.ret.op = phi i64 [ %call30, %cont28 ], [ 0, %cont25 ], [ 0, %cont21 ], [ 0, %cont17 ], [ 0, %cont10 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  tail call void @rt_leave(ptr %0)
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont3
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont10
  %cons18 = tail call i64 @rt_cons(ptr %0, i64 -4, i64 %cons)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont17
  %cons22 = tail call i64 @rt_cons(ptr %0, i64 -3, i64 %cons18)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont21
  %guard26 = tail call i64 @rt_enter(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont25
  %call30 = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %cons22)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i7, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i7 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %call)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont8
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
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
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont10, %cont17, %cont21, %cont25, %cont28
  %common.ret.op = phi i64 [ %call30, %cont28 ], [ 0, %cont25 ], [ 0, %cont21 ], [ 0, %cont17 ], [ 0, %cont10 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  tail call void @rt_leave(ptr %0)
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont3
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont10
  %cons18 = tail call i64 @rt_cons(ptr %0, i64 -4, i64 %cons)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont17
  %cons22 = tail call i64 @rt_cons(ptr %0, i64 -3, i64 %cons18)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont21
  %guard26 = tail call i64 @rt_enter(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont25
  %call30 = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %cons22)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i7, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i7 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %call)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont8
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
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
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont10, %cont17, %cont21, %cont25, %cont28
  %common.ret.op = phi i64 [ %call30, %cont28 ], [ 0, %cont25 ], [ 0, %cont21 ], [ 0, %cont17 ], [ 0, %cont10 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  tail call void @rt_leave(ptr %0)
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont3
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont10
  %cons18 = tail call i64 @rt_cons(ptr %0, i64 -4, i64 %cons)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont17
  %cons22 = tail call i64 @rt_cons(ptr %0, i64 -3, i64 %cons18)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont21
  %guard26 = tail call i64 @rt_enter(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont25
  %call30 = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %cons22)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i7, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i7 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %call)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont8
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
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
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont10, %cont17, %cont21, %cont25, %cont28
  %common.ret.op = phi i64 [ %call30, %cont28 ], [ 0, %cont25 ], [ 0, %cont21 ], [ 0, %cont17 ], [ 0, %cont10 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  tail call void @rt_leave(ptr %0)
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont3
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont10
  %cons18 = tail call i64 @rt_cons(ptr %0, i64 -4, i64 %cons)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont17
  %cons22 = tail call i64 @rt_cons(ptr %0, i64 -3, i64 %cons18)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont21
  %guard26 = tail call i64 @rt_enter(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont25
  %call30 = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %cons22)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i7, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i7 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 %call)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont8
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont8
  %res = extractvalue { i64, i1 } %addo, 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
