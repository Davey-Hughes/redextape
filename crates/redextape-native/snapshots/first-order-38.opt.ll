;; first-order-38
;; source:
;;   fn v(x) { x * 10 } fn b(x) { x + 1 } fn ap(g, x) { g(x) } ap(v, 1) + ap(b, 1) + b(5)
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont7, %trap, %cont15, %trap26, %cont27
  %common.ret.op = phi i64 [ %res24, %cont27 ], [ 0, %trap26 ], [ 0, %cont15 ], [ 0, %trap ], [ 0, %cont7 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ap.8(ptr %0, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %cons4 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard5 = tail call i64 @rt_faulted(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %cont7, label %common.ret

cont7:                                            ; preds = %cont3
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont7
  %call13 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons4)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call13)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont15

trap:                                             ; preds = %cont10
  %trap16 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont15:                                           ; preds = %cont10
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  tail call void @rt_leave(ptr %0)
  %addo23 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 6)
  %ovf25 = extractvalue { i64, i1 } %addo23, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont19
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont19
  %res24 = extractvalue { i64, i1 } %addo23, 0
  br label %common.ret
}

define private fastcc i64 @ap.8(ptr %0, i64 %1) unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply1.2.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply1.2.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.2.exit"

i19.i:                                            ; preds = %cont.i
  %head4.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard5.i = tail call i64 @rt_faulted(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  br i1 %trip6.not.i, label %cont7.i, label %"$apply1.2.exit"

i24.i:                                            ; preds = %cont7.i
  %guard12.i = tail call i64 @rt_enter(ptr %0)
  %trip13.not.i = icmp eq i64 %guard12.i, 0
  br i1 %trip13.not.i, label %cont14.i, label %"$apply1.2.exit"

i28.i:                                            ; preds = %cont7.i
  %head16.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard17.i = tail call i64 @rt_faulted(ptr %0)
  %trip18.not.i = icmp eq i64 %guard17.i, 0
  %spec.select.i = select i1 %trip18.not.i, i64 %head16.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.2.exit", label %i19.i

cont7.i:                                          ; preds = %i19.i
  %cmp8.not.i = icmp eq i64 %head4.i, 1
  br i1 %cmp8.not.i, label %i24.i, label %i28.i

cont14.i:                                         ; preds = %i24.i
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i19.i, %i24.i, %i28.i, %cont.i, %cont14.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i28.i ], [ 0, %i24.i ], [ 0, %i19.i ], [ 2, %cont14.i ], [ 10, %cont.i ]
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

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define range(i64 -9223372036854775802, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont7, %trap, %cont15, %trap26, %cont27
  %common.ret.op = phi i64 [ %res24, %cont27 ], [ 0, %trap26 ], [ 0, %cont15 ], [ 0, %trap ], [ 0, %cont7 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ap.8(ptr %0, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %cons4 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard5 = tail call i64 @rt_faulted(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %cont7, label %common.ret

cont7:                                            ; preds = %cont3
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont7
  %call13 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons4)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call13)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont15

trap:                                             ; preds = %cont10
  %trap16 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont15:                                           ; preds = %cont10
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  tail call void @rt_leave(ptr %0)
  %addo23 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 6)
  %ovf25 = extractvalue { i64, i1 } %addo23, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont19
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont19
  %res24 = extractvalue { i64, i1 } %addo23, 0
  br label %common.ret
}

define private fastcc i64 @ap.8(ptr %0, i64 %1) unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply1.2.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply1.2.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.2.exit"

i19.i:                                            ; preds = %cont.i
  %head4.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard5.i = tail call i64 @rt_faulted(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  br i1 %trip6.not.i, label %cont7.i, label %"$apply1.2.exit"

i24.i:                                            ; preds = %cont7.i
  %guard12.i = tail call i64 @rt_enter(ptr %0)
  %trip13.not.i = icmp eq i64 %guard12.i, 0
  br i1 %trip13.not.i, label %cont14.i, label %"$apply1.2.exit"

i28.i:                                            ; preds = %cont7.i
  %head16.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard17.i = tail call i64 @rt_faulted(ptr %0)
  %trip18.not.i = icmp eq i64 %guard17.i, 0
  %spec.select.i = select i1 %trip18.not.i, i64 %head16.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.2.exit", label %i19.i

cont7.i:                                          ; preds = %i19.i
  %cmp8.not.i = icmp eq i64 %head4.i, 1
  br i1 %cmp8.not.i, label %i24.i, label %i28.i

cont14.i:                                         ; preds = %i24.i
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i19.i, %i24.i, %i28.i, %cont.i, %cont14.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i28.i ], [ 0, %i24.i ], [ 0, %i19.i ], [ 2, %cont14.i ], [ 10, %cont.i ]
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

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define range(i64 -9223372036854775802, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont7, %trap, %cont15, %trap26, %cont27
  %common.ret.op = phi i64 [ %res24, %cont27 ], [ 0, %trap26 ], [ 0, %cont15 ], [ 0, %trap ], [ 0, %cont7 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ap.8(ptr %0, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %cons4 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard5 = tail call i64 @rt_faulted(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %cont7, label %common.ret

cont7:                                            ; preds = %cont3
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont7
  %call13 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons4)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call13)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont15

trap:                                             ; preds = %cont10
  %trap16 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont15:                                           ; preds = %cont10
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  tail call void @rt_leave(ptr %0)
  %addo23 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 6)
  %ovf25 = extractvalue { i64, i1 } %addo23, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont19
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont19
  %res24 = extractvalue { i64, i1 } %addo23, 0
  br label %common.ret
}

define private fastcc i64 @ap.8(ptr %0, i64 %1) unnamed_addr {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply1.2.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply1.2.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.2.exit"

i19.i:                                            ; preds = %cont.i
  %head4.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard5.i = tail call i64 @rt_faulted(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  br i1 %trip6.not.i, label %cont7.i, label %"$apply1.2.exit"

i24.i:                                            ; preds = %cont7.i
  %guard12.i = tail call i64 @rt_enter(ptr %0)
  %trip13.not.i = icmp eq i64 %guard12.i, 0
  br i1 %trip13.not.i, label %cont14.i, label %"$apply1.2.exit"

i28.i:                                            ; preds = %cont7.i
  %head16.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard17.i = tail call i64 @rt_faulted(ptr %0)
  %trip18.not.i = icmp eq i64 %guard17.i, 0
  %spec.select.i = select i1 %trip18.not.i, i64 %head16.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.2.exit", label %i19.i

cont7.i:                                          ; preds = %i19.i
  %cmp8.not.i = icmp eq i64 %head4.i, 1
  br i1 %cmp8.not.i, label %i24.i, label %i28.i

cont14.i:                                         ; preds = %i24.i
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i19.i, %i24.i, %i28.i, %cont.i, %cont14.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i28.i ], [ 0, %i24.i ], [ 0, %i19.i ], [ 2, %cont14.i ], [ 10, %cont.i ]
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

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define range(i64 -9223372036854775802, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont7, %trap, %cont15, %trap26, %cont27
  %common.ret.op = phi i64 [ %res24, %cont27 ], [ 0, %trap26 ], [ 0, %cont15 ], [ 0, %trap ], [ 0, %cont7 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ap.8(ptr %0, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %cons4 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard5 = tail call i64 @rt_faulted(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %cont7, label %common.ret

cont7:                                            ; preds = %cont3
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont7
  %call13 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons4)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call13)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont15

trap:                                             ; preds = %cont10
  %trap16 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont15:                                           ; preds = %cont10
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  tail call void @rt_leave(ptr %0)
  %addo23 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 6)
  %ovf25 = extractvalue { i64, i1 } %addo23, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont19
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont19
  %res24 = extractvalue { i64, i1 } %addo23, 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @ap.8(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply1.2.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply1.2.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.2.exit"

i19.i:                                            ; preds = %cont.i
  %head4.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard5.i = tail call i64 @rt_faulted(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  br i1 %trip6.not.i, label %cont7.i, label %"$apply1.2.exit"

i24.i:                                            ; preds = %cont7.i
  %guard12.i = tail call i64 @rt_enter(ptr %0)
  %trip13.not.i = icmp eq i64 %guard12.i, 0
  br i1 %trip13.not.i, label %cont14.i, label %"$apply1.2.exit"

i28.i:                                            ; preds = %cont7.i
  %head16.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard17.i = tail call i64 @rt_faulted(ptr %0)
  %trip18.not.i = icmp eq i64 %guard17.i, 0
  %spec.select.i = select i1 %trip18.not.i, i64 %head16.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.2.exit", label %i19.i

cont7.i:                                          ; preds = %i19.i
  %cmp8.not.i = icmp eq i64 %head4.i, 1
  br i1 %cmp8.not.i, label %i24.i, label %i28.i

cont14.i:                                         ; preds = %i24.i
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i19.i, %i24.i, %i28.i, %cont.i, %cont14.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i28.i ], [ 0, %i24.i ], [ 0, %i19.i ], [ 2, %cont14.i ], [ 10, %cont.i ]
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

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define range(i64 -9223372036854775802, -9223372036854775808) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3, %cont7, %trap, %cont15, %trap26, %cont27
  %common.ret.op = phi i64 [ %res24, %cont27 ], [ 0, %trap26 ], [ 0, %cont15 ], [ 0, %trap ], [ 0, %cont7 ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ap.8(ptr %0, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %cons4 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard5 = tail call i64 @rt_faulted(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %cont7, label %common.ret

cont7:                                            ; preds = %cont3
  %guard8 = tail call i64 @rt_enter(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont7
  %call13 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons4)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call13)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont15

trap:                                             ; preds = %cont10
  %trap16 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont15:                                           ; preds = %cont10
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  tail call void @rt_leave(ptr %0)
  %addo23 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 6)
  %ovf25 = extractvalue { i64, i1 } %addo23, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont19
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont19
  %res24 = extractvalue { i64, i1 } %addo23, 0
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @ap.8(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %"$apply1.2.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$apply1.2.exit" ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.2.exit"

i19.i:                                            ; preds = %cont.i
  %head4.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard5.i = tail call i64 @rt_faulted(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  br i1 %trip6.not.i, label %cont7.i, label %"$apply1.2.exit"

i24.i:                                            ; preds = %cont7.i
  %guard12.i = tail call i64 @rt_enter(ptr %0)
  %trip13.not.i = icmp eq i64 %guard12.i, 0
  br i1 %trip13.not.i, label %cont14.i, label %"$apply1.2.exit"

i28.i:                                            ; preds = %cont7.i
  %head16.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard17.i = tail call i64 @rt_faulted(ptr %0)
  %trip18.not.i = icmp eq i64 %guard17.i, 0
  %spec.select.i = select i1 %trip18.not.i, i64 %head16.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.2.exit", label %i19.i

cont7.i:                                          ; preds = %i19.i
  %cmp8.not.i = icmp eq i64 %head4.i, 1
  br i1 %cmp8.not.i, label %i24.i, label %i28.i

cont14.i:                                         ; preds = %i24.i
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i19.i, %i24.i, %i28.i, %cont.i, %cont14.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i28.i ], [ 0, %i24.i ], [ 0, %i19.i ], [ 2, %cont14.i ], [ 10, %cont.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
