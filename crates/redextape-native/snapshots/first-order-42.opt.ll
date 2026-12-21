;; first-order-42
;; source:
;;   let n = 7; fn tail(x) { x + 1 } fn ap(g, y) { g(y) } tail(3) + ap(tail, 2) + ap(|y| y + n, 5)
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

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

common.ret:                                       ; preds = %prologue, %cont, %cont3, %trap, %cont10, %cont15, %cont19, %trap30, %cont31
  %common.ret.op = phi i64 [ %res28, %cont31 ], [ 0, %trap30 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %trap ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard1 = tail call i64 @rt_faulted(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %guard4 = tail call i64 @rt_enter(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont3
  %call8 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons, i64 2)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call8, i64 4)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont6
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont6
  %cons12 = tail call i64 @rt_cons(ptr %0, i64 7, i64 0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %cons16 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call25 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons16, i64 5)
  tail call void @rt_leave(ptr %0)
  %addo27 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 %call25)
  %ovf29 = extractvalue { i64, i1 } %addo27, 1
  br i1 %ovf29, label %trap30, label %cont31

trap30:                                           ; preds = %cont22
  %trap32 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont31:                                           ; preds = %cont22
  %res28 = extractvalue { i64, i1 } %addo27, 0
  br label %common.ret
}

define private fastcc i64 @ap.8(ptr %0, i64 %1, i64 range(i64 2, 6) %2) unnamed_addr {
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

i14.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply1.2.exit"

i18.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %"$apply1.2.exit"

i23.i:                                            ; preds = %cont9.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14.i = tail call i64 @rt_faulted(ptr %0)
  %trip15.not.i = icmp eq i64 %guard14.i, 0
  br i1 %trip15.not.i, label %cont16.i, label %"$apply1.2.exit"

i32.i:                                            ; preds = %cont9.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  %spec.select.i = select i1 %trip26.not.i, i64 %head24.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i14.i, label %i18.i

cont3.i:                                          ; preds = %i14.i
  %addo.i.i = add nuw nsw i64 %2, 1
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

cont9.i:                                          ; preds = %i18.i
  %cmp10.not.i = icmp eq i64 %head6.i, 1
  br i1 %cmp10.not.i, label %i23.i, label %i32.i

cont16.i:                                         ; preds = %i23.i
  %head17.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard18.i = tail call i64 @rt_faulted(ptr %0)
  %trip19.not.i = icmp eq i64 %guard18.i, 0
  br i1 %trip19.not.i, label %cont20.i, label %"$apply1.2.exit"

cont20.i:                                         ; preds = %cont16.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 range(i64 2, 6) %2, i64 %head17.i)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont22.i

trap.i:                                           ; preds = %cont20.i
  %trap23.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.2.exit"

cont22.i:                                         ; preds = %cont20.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i14.i, %i18.i, %i23.i, %i32.i, %cont3.i, %cont16.i, %trap.i, %cont22.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i32.i ], [ 0, %trap.i ], [ 0, %cont16.i ], [ 0, %i23.i ], [ 0, %i18.i ], [ 0, %i14.i ], [ %res.i, %cont22.i ], [ %addo.i.i, %cont3.i ]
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

common.ret:                                       ; preds = %prologue, %cont, %cont3, %trap, %cont10, %cont15, %cont19, %trap30, %cont31
  %common.ret.op = phi i64 [ %res28, %cont31 ], [ 0, %trap30 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %trap ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard1 = tail call i64 @rt_faulted(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %guard4 = tail call i64 @rt_enter(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont3
  %call8 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons, i64 2)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call8, i64 4)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont6
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont6
  %cons12 = tail call i64 @rt_cons(ptr %0, i64 7, i64 0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %cons16 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call25 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons16, i64 5)
  tail call void @rt_leave(ptr %0)
  %addo27 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 %call25)
  %ovf29 = extractvalue { i64, i1 } %addo27, 1
  br i1 %ovf29, label %trap30, label %cont31

trap30:                                           ; preds = %cont22
  %trap32 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont31:                                           ; preds = %cont22
  %res28 = extractvalue { i64, i1 } %addo27, 0
  br label %common.ret
}

define private fastcc i64 @ap.8(ptr %0, i64 %1, i64 range(i64 2, 6) %2) unnamed_addr {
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

i14.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply1.2.exit"

i18.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %"$apply1.2.exit"

i23.i:                                            ; preds = %cont9.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14.i = tail call i64 @rt_faulted(ptr %0)
  %trip15.not.i = icmp eq i64 %guard14.i, 0
  br i1 %trip15.not.i, label %cont16.i, label %"$apply1.2.exit"

i32.i:                                            ; preds = %cont9.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  %spec.select.i = select i1 %trip26.not.i, i64 %head24.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i14.i, label %i18.i

cont3.i:                                          ; preds = %i14.i
  %addo.i.i = add nuw nsw i64 %2, 1
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

cont9.i:                                          ; preds = %i18.i
  %cmp10.not.i = icmp eq i64 %head6.i, 1
  br i1 %cmp10.not.i, label %i23.i, label %i32.i

cont16.i:                                         ; preds = %i23.i
  %head17.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard18.i = tail call i64 @rt_faulted(ptr %0)
  %trip19.not.i = icmp eq i64 %guard18.i, 0
  br i1 %trip19.not.i, label %cont20.i, label %"$apply1.2.exit"

cont20.i:                                         ; preds = %cont16.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 range(i64 2, 6) %2, i64 %head17.i)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont22.i

trap.i:                                           ; preds = %cont20.i
  %trap23.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.2.exit"

cont22.i:                                         ; preds = %cont20.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i14.i, %i18.i, %i23.i, %i32.i, %cont3.i, %cont16.i, %trap.i, %cont22.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i32.i ], [ 0, %trap.i ], [ 0, %cont16.i ], [ 0, %i23.i ], [ 0, %i18.i ], [ 0, %i14.i ], [ %res.i, %cont22.i ], [ %addo.i.i, %cont3.i ]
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

common.ret:                                       ; preds = %prologue, %cont, %cont3, %trap, %cont10, %cont15, %cont19, %trap30, %cont31
  %common.ret.op = phi i64 [ %res28, %cont31 ], [ 0, %trap30 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %trap ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard1 = tail call i64 @rt_faulted(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %guard4 = tail call i64 @rt_enter(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont3
  %call8 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons, i64 2)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call8, i64 4)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont6
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont6
  %cons12 = tail call i64 @rt_cons(ptr %0, i64 7, i64 0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %cons16 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call25 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons16, i64 5)
  tail call void @rt_leave(ptr %0)
  %addo27 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 %call25)
  %ovf29 = extractvalue { i64, i1 } %addo27, 1
  br i1 %ovf29, label %trap30, label %cont31

trap30:                                           ; preds = %cont22
  %trap32 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont31:                                           ; preds = %cont22
  %res28 = extractvalue { i64, i1 } %addo27, 0
  br label %common.ret
}

define private fastcc i64 @ap.8(ptr %0, i64 %1, i64 range(i64 2, 6) %2) unnamed_addr {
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

i14.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply1.2.exit"

i18.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %"$apply1.2.exit"

i23.i:                                            ; preds = %cont9.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14.i = tail call i64 @rt_faulted(ptr %0)
  %trip15.not.i = icmp eq i64 %guard14.i, 0
  br i1 %trip15.not.i, label %cont16.i, label %"$apply1.2.exit"

i32.i:                                            ; preds = %cont9.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  %spec.select.i = select i1 %trip26.not.i, i64 %head24.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i14.i, label %i18.i

cont3.i:                                          ; preds = %i14.i
  %addo.i.i = add nuw nsw i64 %2, 1
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

cont9.i:                                          ; preds = %i18.i
  %cmp10.not.i = icmp eq i64 %head6.i, 1
  br i1 %cmp10.not.i, label %i23.i, label %i32.i

cont16.i:                                         ; preds = %i23.i
  %head17.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard18.i = tail call i64 @rt_faulted(ptr %0)
  %trip19.not.i = icmp eq i64 %guard18.i, 0
  br i1 %trip19.not.i, label %cont20.i, label %"$apply1.2.exit"

cont20.i:                                         ; preds = %cont16.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 range(i64 2, 6) %2, i64 %head17.i)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont22.i

trap.i:                                           ; preds = %cont20.i
  %trap23.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.2.exit"

cont22.i:                                         ; preds = %cont20.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i14.i, %i18.i, %i23.i, %i32.i, %cont3.i, %cont16.i, %trap.i, %cont22.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i32.i ], [ 0, %trap.i ], [ 0, %cont16.i ], [ 0, %i23.i ], [ 0, %i18.i ], [ 0, %i14.i ], [ %res.i, %cont22.i ], [ %addo.i.i, %cont3.i ]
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

common.ret:                                       ; preds = %prologue, %cont, %cont3, %trap, %cont10, %cont15, %cont19, %trap30, %cont31
  %common.ret.op = phi i64 [ %res28, %cont31 ], [ 0, %trap30 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %trap ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard1 = tail call i64 @rt_faulted(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %guard4 = tail call i64 @rt_enter(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont3
  %call8 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons, i64 2)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call8, i64 4)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont6
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont6
  %cons12 = tail call i64 @rt_cons(ptr %0, i64 7, i64 0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %cons16 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call25 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons16, i64 5)
  tail call void @rt_leave(ptr %0)
  %addo27 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 %call25)
  %ovf29 = extractvalue { i64, i1 } %addo27, 1
  br i1 %ovf29, label %trap30, label %cont31

trap30:                                           ; preds = %cont22
  %trap32 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont31:                                           ; preds = %cont22
  %res28 = extractvalue { i64, i1 } %addo27, 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @ap.8(ptr %0, i64 %1, i64 range(i64 2, 6) %2) unnamed_addr #1 {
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

i14.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply1.2.exit"

i18.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %"$apply1.2.exit"

i23.i:                                            ; preds = %cont9.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14.i = tail call i64 @rt_faulted(ptr %0)
  %trip15.not.i = icmp eq i64 %guard14.i, 0
  br i1 %trip15.not.i, label %cont16.i, label %"$apply1.2.exit"

i32.i:                                            ; preds = %cont9.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  %spec.select.i = select i1 %trip26.not.i, i64 %head24.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i14.i, label %i18.i

cont3.i:                                          ; preds = %i14.i
  %addo.i.i = add nuw nsw i64 %2, 1
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

cont9.i:                                          ; preds = %i18.i
  %cmp10.not.i = icmp eq i64 %head6.i, 1
  br i1 %cmp10.not.i, label %i23.i, label %i32.i

cont16.i:                                         ; preds = %i23.i
  %head17.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard18.i = tail call i64 @rt_faulted(ptr %0)
  %trip19.not.i = icmp eq i64 %guard18.i, 0
  br i1 %trip19.not.i, label %cont20.i, label %"$apply1.2.exit"

cont20.i:                                         ; preds = %cont16.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 range(i64 2, 6) %2, i64 %head17.i)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont22.i

trap.i:                                           ; preds = %cont20.i
  %trap23.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.2.exit"

cont22.i:                                         ; preds = %cont20.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i14.i, %i18.i, %i23.i, %i32.i, %cont3.i, %cont16.i, %trap.i, %cont22.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i32.i ], [ 0, %trap.i ], [ 0, %cont16.i ], [ 0, %i23.i ], [ 0, %i18.i ], [ 0, %i14.i ], [ %res.i, %cont22.i ], [ %addo.i.i, %cont3.i ]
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

common.ret:                                       ; preds = %prologue, %cont, %cont3, %trap, %cont10, %cont15, %cont19, %trap30, %cont31
  %common.ret.op = phi i64 [ %res28, %cont31 ], [ 0, %trap30 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %trap ], [ 0, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard1 = tail call i64 @rt_faulted(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %guard4 = tail call i64 @rt_enter(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont3
  %call8 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons, i64 2)
  tail call void @rt_leave(ptr %0)
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call8, i64 4)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

trap:                                             ; preds = %cont6
  %trap11 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont10:                                           ; preds = %cont6
  %cons12 = tail call i64 @rt_cons(ptr %0, i64 7, i64 0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %cons16 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call25 = tail call fastcc i64 @ap.8(ptr %0, i64 %cons16, i64 5)
  tail call void @rt_leave(ptr %0)
  %addo27 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 %call25)
  %ovf29 = extractvalue { i64, i1 } %addo27, 1
  br i1 %ovf29, label %trap30, label %cont31

trap30:                                           ; preds = %cont22
  %trap32 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont31:                                           ; preds = %cont22
  %res28 = extractvalue { i64, i1 } %addo27, 0
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @ap.8(ptr %0, i64 %1, i64 range(i64 2, 6) %2) unnamed_addr #1 {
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

i14.i:                                            ; preds = %cont.i
  %guard1.i = tail call i64 @rt_enter(ptr %0)
  %trip2.not.i = icmp eq i64 %guard1.i, 0
  br i1 %trip2.not.i, label %cont3.i, label %"$apply1.2.exit"

i18.i:                                            ; preds = %cont.i
  %head6.i = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7.i = tail call i64 @rt_faulted(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %"$apply1.2.exit"

i23.i:                                            ; preds = %cont9.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14.i = tail call i64 @rt_faulted(ptr %0)
  %trip15.not.i = icmp eq i64 %guard14.i, 0
  br i1 %trip15.not.i, label %cont16.i, label %"$apply1.2.exit"

i32.i:                                            ; preds = %cont9.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  %spec.select.i = select i1 %trip26.not.i, i64 %head24.i, i64 0
  br label %"$apply1.2.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i14.i, label %i18.i

cont3.i:                                          ; preds = %i14.i
  %addo.i.i = add nuw nsw i64 %2, 1
  tail call void @rt_leave(ptr %0)
  br label %"$apply1.2.exit"

cont9.i:                                          ; preds = %i18.i
  %cmp10.not.i = icmp eq i64 %head6.i, 1
  br i1 %cmp10.not.i, label %i23.i, label %i32.i

cont16.i:                                         ; preds = %i23.i
  %head17.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard18.i = tail call i64 @rt_faulted(ptr %0)
  %trip19.not.i = icmp eq i64 %guard18.i, 0
  br i1 %trip19.not.i, label %cont20.i, label %"$apply1.2.exit"

cont20.i:                                         ; preds = %cont16.i
  %addo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 range(i64 2, 6) %2, i64 %head17.i)
  %ovf.i = extractvalue { i64, i1 } %addo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont22.i

trap.i:                                           ; preds = %cont20.i
  %trap23.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.2.exit"

cont22.i:                                         ; preds = %cont20.i
  %res.i = extractvalue { i64, i1 } %addo.i, 0
  br label %"$apply1.2.exit"

"$apply1.2.exit":                                 ; preds = %cont, %i14.i, %i18.i, %i23.i, %i32.i, %cont3.i, %cont16.i, %trap.i, %cont22.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i32.i ], [ 0, %trap.i ], [ 0, %cont16.i ], [ 0, %i23.i ], [ 0, %i18.i ], [ 0, %i14.i ], [ %res.i, %cont22.i ], [ %addo.i.i, %cont3.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
