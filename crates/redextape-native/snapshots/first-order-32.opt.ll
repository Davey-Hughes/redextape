;; first-order-32
;; source:
;;   fn ev(n,k){ if n == 0 { k(1) } else { od(n - 1, k) } } fn od(n,k){ if n == 0 { k(0) } else { ev(n - 1, k) } } fn id(x){ x } ev(4, id)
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

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3
  %common.ret.op = phi i64 [ %call, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ev.4(ptr %0, i64 4, i64 %cons)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1, i64 range(i64 0, 2) %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i11:                                              ; preds = %cont
  %head1 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %spec.select = select i1 %trip3.not, i64 %head1, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i11, %cont, %prologue
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i11 ], [ %2, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %common.ret, label %i11
}

define private fastcc i64 @ev.4(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %i21, label %i27

i21:                                              ; preds = %prologue
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i27:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont4

common.ret:                                       ; preds = %"$apply1.0.exit", %od.5.exit, %i21, %trap, %cont4
  %common.ret.op = phi i64 [ 0, %i21 ], [ 0, %cont4 ], [ 0, %trap ], [ %common.ret.op.i20, %od.5.exit ], [ %common.ret.op.i, %"$apply1.0.exit" ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i21
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i11.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  %spec.select.i = select i1 %trip3.not.i, i64 %head1.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.0.exit", label %i11.i

"$apply1.0.exit":                                 ; preds = %cont, %i11.i, %cont.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i11.i ], [ 1, %cont.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret

trap:                                             ; preds = %i27
  %trap5 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont4:                                            ; preds = %i27
  %guard7 = tail call i64 @rt_enter(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

cont9:                                            ; preds = %cont4
  %cmp.not.i19 = icmp eq i64 %res, 0
  br i1 %cmp.not.i19, label %i41.i, label %i47.i

i41.i:                                            ; preds = %cont9
  %guard.i21 = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i22 = icmp eq i64 %guard.i21, 0
  br i1 %trip.not.i22, label %cont.i23, label %od.5.exit

i47.i:                                            ; preds = %cont9
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont4.i

cont.i23:                                         ; preds = %i41.i
  %call.i = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %2, i64 0), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

trap.i:                                           ; preds = %i47.i
  %trap5.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %od.5.exit

cont4.i:                                          ; preds = %i47.i
  %guard7.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %od.5.exit

cont9.i:                                          ; preds = %cont4.i
  %call12.i = tail call fastcc i64 @ev.4(ptr %0, i64 %res.i, i64 %2), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

od.5.exit:                                        ; preds = %i41.i, %cont.i23, %trap.i, %cont4.i, %cont9.i
  %common.ret.op.i20 = phi i64 [ 0, %i41.i ], [ 0, %cont4.i ], [ 0, %trap.i ], [ %call12.i, %cont9.i ], [ %call.i, %cont.i23 ]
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

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3
  %common.ret.op = phi i64 [ %call, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ev.4(ptr %0, i64 4, i64 %cons)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1, i64 range(i64 0, 2) %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i11:                                              ; preds = %cont
  %head1 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %spec.select = select i1 %trip3.not, i64 %head1, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i11, %cont, %prologue
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i11 ], [ %2, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %common.ret, label %i11
}

define private fastcc i64 @ev.4(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %i21, label %i27

i21:                                              ; preds = %prologue
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i27:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont4

common.ret:                                       ; preds = %"$apply1.0.exit", %od.5.exit, %i21, %trap, %cont4
  %common.ret.op = phi i64 [ 0, %i21 ], [ 0, %cont4 ], [ 0, %trap ], [ %common.ret.op.i20, %od.5.exit ], [ %common.ret.op.i, %"$apply1.0.exit" ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i21
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i11.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  %spec.select.i = select i1 %trip3.not.i, i64 %head1.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.0.exit", label %i11.i

"$apply1.0.exit":                                 ; preds = %cont, %i11.i, %cont.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i11.i ], [ 1, %cont.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret

trap:                                             ; preds = %i27
  %trap5 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont4:                                            ; preds = %i27
  %guard7 = tail call i64 @rt_enter(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

cont9:                                            ; preds = %cont4
  %cmp.not.i19 = icmp eq i64 %res, 0
  br i1 %cmp.not.i19, label %i41.i, label %i47.i

i41.i:                                            ; preds = %cont9
  %guard.i21 = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i22 = icmp eq i64 %guard.i21, 0
  br i1 %trip.not.i22, label %cont.i23, label %od.5.exit

i47.i:                                            ; preds = %cont9
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont4.i

cont.i23:                                         ; preds = %i41.i
  %call.i = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %2, i64 0), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

trap.i:                                           ; preds = %i47.i
  %trap5.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %od.5.exit

cont4.i:                                          ; preds = %i47.i
  %guard7.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %od.5.exit

cont9.i:                                          ; preds = %cont4.i
  %call12.i = tail call fastcc i64 @ev.4(ptr %0, i64 %res.i, i64 %2), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

od.5.exit:                                        ; preds = %i41.i, %cont.i23, %trap.i, %cont4.i, %cont9.i
  %common.ret.op.i20 = phi i64 [ 0, %i41.i ], [ 0, %cont4.i ], [ 0, %trap.i ], [ %call12.i, %cont9.i ], [ %call.i, %cont.i23 ]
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

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3
  %common.ret.op = phi i64 [ %call, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ev.4(ptr %0, i64 4, i64 %cons)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1, i64 range(i64 0, 2) %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i11:                                              ; preds = %cont
  %head1 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %spec.select = select i1 %trip3.not, i64 %head1, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i11, %cont, %prologue
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i11 ], [ %2, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %common.ret, label %i11
}

define private fastcc i64 @ev.4(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %i21, label %i27

i21:                                              ; preds = %prologue
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i27:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont4

common.ret:                                       ; preds = %"$apply1.0.exit", %od.5.exit, %i21, %trap, %cont4
  %common.ret.op = phi i64 [ 0, %i21 ], [ 0, %cont4 ], [ 0, %trap ], [ %common.ret.op.i20, %od.5.exit ], [ %common.ret.op.i, %"$apply1.0.exit" ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i21
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i11.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  %spec.select.i = select i1 %trip3.not.i, i64 %head1.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %"$apply1.0.exit", label %i11.i

"$apply1.0.exit":                                 ; preds = %cont, %i11.i, %cont.i
  %common.ret.op.i = phi i64 [ 0, %cont ], [ %spec.select.i, %i11.i ], [ 1, %cont.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret

trap:                                             ; preds = %i27
  %trap5 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont4:                                            ; preds = %i27
  %guard7 = tail call i64 @rt_enter(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

cont9:                                            ; preds = %cont4
  %cmp.not.i19 = icmp eq i64 %res, 0
  br i1 %cmp.not.i19, label %i41.i, label %i47.i

i41.i:                                            ; preds = %cont9
  %guard.i21 = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i22 = icmp eq i64 %guard.i21, 0
  br i1 %trip.not.i22, label %cont.i23, label %od.5.exit

i47.i:                                            ; preds = %cont9
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont4.i

cont.i23:                                         ; preds = %i41.i
  %call.i = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %2, i64 0), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

trap.i:                                           ; preds = %i47.i
  %trap5.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %od.5.exit

cont4.i:                                          ; preds = %i47.i
  %guard7.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %od.5.exit

cont9.i:                                          ; preds = %cont4.i
  %call12.i = tail call fastcc i64 @ev.4(ptr %0, i64 %res.i, i64 %2), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

od.5.exit:                                        ; preds = %i41.i, %cont.i23, %trap.i, %cont4.i, %cont9.i
  %common.ret.op.i20 = phi i64 [ 0, %i41.i ], [ 0, %cont4.i ], [ 0, %trap.i ], [ %call12.i, %cont9.i ], [ %call.i, %cont.i23 ]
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

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3
  %common.ret.op = phi i64 [ %call, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ev.4(ptr %0, i64 4, i64 %cons)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1, i64 range(i64 0, 2) %2) unnamed_addr #0 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i11:                                              ; preds = %cont
  %head1 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %spec.select = select i1 %trip3.not, i64 %head1, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i11, %cont, %prologue
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i11 ], [ %2, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %common.ret, label %i11
}

; Function Attrs: optsize
define private fastcc i64 @ev.4(ptr %0, i64 %1, i64 %2) unnamed_addr #0 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %i21, label %i27

i21:                                              ; preds = %prologue
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i27:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont4

common.ret:                                       ; preds = %cont, %od.5.exit, %i21, %trap, %cont4
  %common.ret.op = phi i64 [ 0, %i21 ], [ 0, %cont4 ], [ 0, %trap ], [ %common.ret.op.i, %od.5.exit ], [ %call, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i21
  %call = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %2, i64 1)
  tail call void @rt_leave(ptr %0)
  br label %common.ret

trap:                                             ; preds = %i27
  %trap5 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont4:                                            ; preds = %i27
  %guard7 = tail call i64 @rt_enter(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

cont9:                                            ; preds = %cont4
  %cmp.not.i = icmp eq i64 %res, 0
  br i1 %cmp.not.i, label %i41.i, label %i47.i

i41.i:                                            ; preds = %cont9
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %od.5.exit

i47.i:                                            ; preds = %cont9
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont4.i

cont.i:                                           ; preds = %i41.i
  %call.i = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %2, i64 0), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

trap.i:                                           ; preds = %i47.i
  %trap5.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %od.5.exit

cont4.i:                                          ; preds = %i47.i
  %guard7.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %od.5.exit

cont9.i:                                          ; preds = %cont4.i
  %call12.i = tail call fastcc i64 @ev.4(ptr %0, i64 %res.i, i64 %2), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

od.5.exit:                                        ; preds = %i41.i, %cont.i, %trap.i, %cont4.i, %cont9.i
  %common.ret.op.i = phi i64 [ 0, %i41.i ], [ 0, %cont4.i ], [ 0, %trap.i ], [ %call12.i, %cont9.i ], [ %call.i, %cont.i ]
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

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #0 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont3
  %common.ret.op = phi i64 [ %call, %cont3 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

cont3:                                            ; preds = %cont
  %call = tail call fastcc i64 @ev.4(ptr %0, i64 4, i64 %cons)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1, i64 range(i64 0, 2) %2) unnamed_addr #0 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i11:                                              ; preds = %cont
  %head1 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %spec.select = select i1 %trip3.not, i64 %head1, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i11, %cont, %prologue
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i11 ], [ %2, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %common.ret, label %i11
}

; Function Attrs: minsize optsize
define private fastcc i64 @ev.4(ptr %0, i64 %1, i64 %2) unnamed_addr #0 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %i21, label %i27

i21:                                              ; preds = %prologue
  %guard = tail call i64 @rt_enter(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i27:                                              ; preds = %prologue
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont4

common.ret:                                       ; preds = %cont, %od.5.exit, %i21, %trap, %cont4
  %common.ret.op = phi i64 [ 0, %i21 ], [ 0, %cont4 ], [ 0, %trap ], [ %common.ret.op.i, %od.5.exit ], [ %call, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i21
  %call = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %2, i64 1)
  tail call void @rt_leave(ptr %0)
  br label %common.ret

trap:                                             ; preds = %i27
  %trap5 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont4:                                            ; preds = %i27
  %guard7 = tail call i64 @rt_enter(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

cont9:                                            ; preds = %cont4
  %cmp.not.i = icmp eq i64 %res, 0
  br i1 %cmp.not.i, label %i41.i, label %i47.i

i41.i:                                            ; preds = %cont9
  %guard.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %od.5.exit

i47.i:                                            ; preds = %cont9
  %subo.i = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %res, i64 -1)
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont4.i

cont.i:                                           ; preds = %i41.i
  %call.i = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %2, i64 0), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

trap.i:                                           ; preds = %i47.i
  %trap5.i = tail call i64 @rt_trap(ptr %0, i64 0), !inline_history !0
  br label %od.5.exit

cont4.i:                                          ; preds = %i47.i
  %guard7.i = tail call i64 @rt_enter(ptr %0), !inline_history !0
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %cont9.i, label %od.5.exit

cont9.i:                                          ; preds = %cont4.i
  %call12.i = tail call fastcc i64 @ev.4(ptr %0, i64 %res.i, i64 %2), !inline_history !0
  tail call void @rt_leave(ptr %0), !inline_history !0
  br label %od.5.exit

od.5.exit:                                        ; preds = %i41.i, %cont.i, %trap.i, %cont4.i, %cont9.i
  %common.ret.op.i = phi i64 [ 0, %i41.i ], [ 0, %cont4.i ], [ 0, %trap.i ], [ %call12.i, %cont9.i ], [ %call.i, %cont.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #1

attributes #0 = { minsize optsize }
attributes #1 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }

!0 = distinct !{null}
