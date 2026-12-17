;; example-count-passing
;; source:
;;   let passes = |score| score >= 5;
;;   [3, 7, 5, 2].filter(passes).len()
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont19, %cont22
  %common.ret.op = phi i64 [ %call24, %cont22 ], [ 0, %cont19 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont16
  %call = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %cons13, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call24 = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_len.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret10

i7:                                               ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret10

common.ret10:                                     ; preds = %cont, %i7, %prologue, %cont4
  %common.ret10.op = phi i64 [ %sadd, %cont4 ], [ 0, %prologue ], [ 0, %i7 ], [ 0, %cont ]
  ret i64 %common.ret10.op

cont:                                             ; preds = %i7
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret10

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %call, i64 1)
  br label %common.ret10
}

define private fastcc i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i39, label %common.ret55

i39:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret55

i47:                                              ; preds = %"$apply1.4.exit"
  %head9 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret55

i58.critedge:                                     ; preds = %cont4
  tail call void @rt_leave(ptr %0)
  br label %i58

i58:                                              ; preds = %i58.critedge, %"$apply1.4.exit"
  %tail29 = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret55

common.ret55:                                     ; preds = %cont32, %i58, %cont16, %cont12, %i47, %cont, %i39, %prologue, %cont36, %cont20
  %common.ret55.op = phi i64 [ %call39, %cont36 ], [ %spec.select, %cont20 ], [ 0, %prologue ], [ 0, %i39 ], [ 0, %cont ], [ 0, %i47 ], [ 0, %cont12 ], [ 0, %cont16 ], [ 0, %i58 ], [ 0, %cont32 ]
  ret i64 %common.ret55.op

cont:                                             ; preds = %i39
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret55

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %i58.critedge

i23.i:                                            ; preds = %cont.i
  %cmp1.i = icmp ult i64 %head, 5
  br label %"$apply1.4.exit"

i28.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp ne i64 %guard4.i, 0
  %3 = icmp eq i64 %head3.i, 0
  %4 = select i1 %trip5.not.i, i1 true, i1 %3
  br label %"$apply1.4.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i23.i, label %i28.i

"$apply1.4.exit":                                 ; preds = %i23.i, %i28.i
  %common.ret.op.i = phi i1 [ %cmp1.i, %i23.i ], [ %4, %i28.i ]
  tail call void @rt_leave(ptr %0)
  br i1 %common.ret.op.i, label %i58, label %i47

cont12:                                           ; preds = %i47
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret55

cont16:                                           ; preds = %cont12
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret55

cont20:                                           ; preds = %cont16
  %call23 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head9, i64 %call23)
  %guard25 = tail call i64 @rt_faulted(ptr %0)
  %trip26.not = icmp eq i64 %guard25, 0
  %spec.select = select i1 %trip26.not, i64 %cons, i64 0
  br label %common.ret55

cont32:                                           ; preds = %i58
  %guard34 = tail call i64 @rt_enter(ptr %0)
  %trip35.not = icmp eq i64 %guard34, 0
  br i1 %trip35.not, label %cont36, label %common.ret55

cont36:                                           ; preds = %cont32
  %call39 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail29, i64 %2)
  tail call void @rt_leave(ptr %0)
  br label %common.ret55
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont19, %cont22
  %common.ret.op = phi i64 [ %call24, %cont22 ], [ 0, %cont19 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont16
  %call = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %cons13, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call24 = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_len.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i7, %cont, %cont4
  %common.ret.op = phi i64 [ %sadd, %cont4 ], [ 0, %cont ], [ 0, %i7 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %call, i64 1)
  br label %common.ret
}

define private fastcc i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i39, label %common.ret

i39:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i47:                                              ; preds = %"$apply1.4.exit"
  %head9 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

i58:                                              ; preds = %"$apply1.4.exit.thread", %"$apply1.4.exit"
  %tail29 = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

common.ret:                                       ; preds = %prologue, %i39, %cont, %i47, %cont12, %cont16, %i58, %cont32, %cont36, %cont20
  %common.ret.op = phi i64 [ %call39, %cont36 ], [ %spec.select, %cont20 ], [ 0, %cont32 ], [ 0, %i58 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %i47 ], [ 0, %cont ], [ 0, %i39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i39
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.4.exit.thread"

i23.i:                                            ; preds = %cont.i
  %cmp1.i = icmp ugt i64 %head, 4
  %cmpw2.i = zext i1 %cmp1.i to i64
  br label %"$apply1.4.exit"

i28.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %"$apply1.4.exit", label %"$apply1.4.exit.thread"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i23.i, label %i28.i

"$apply1.4.exit.thread":                          ; preds = %cont4, %i28.i
  tail call void @rt_leave(ptr %0)
  br label %i58

"$apply1.4.exit":                                 ; preds = %i28.i, %i23.i
  %common.ret.op.i = phi i64 [ %cmpw2.i, %i23.i ], [ %head3.i, %i28.i ]
  tail call void @rt_leave(ptr %0)
  %jz7 = icmp eq i64 %common.ret.op.i, 0
  br i1 %jz7, label %i58, label %i47

cont12:                                           ; preds = %i47
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %call23 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head9, i64 %call23)
  %guard25 = tail call i64 @rt_faulted(ptr %0)
  %trip26.not = icmp eq i64 %guard25, 0
  %spec.select = select i1 %trip26.not, i64 %cons, i64 0
  br label %common.ret

cont32:                                           ; preds = %i58
  %guard34 = tail call i64 @rt_enter(ptr %0)
  %trip35.not = icmp eq i64 %guard34, 0
  br i1 %trip35.not, label %cont36, label %common.ret

cont36:                                           ; preds = %cont32
  %call39 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail29, i64 %2)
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

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont19, %cont22
  %common.ret.op = phi i64 [ %call24, %cont22 ], [ 0, %cont19 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont16
  %call = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %cons13, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call24 = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_len.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i7, %cont, %cont4
  %common.ret.op = phi i64 [ %sadd, %cont4 ], [ 0, %cont ], [ 0, %i7 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %call, i64 1)
  br label %common.ret
}

define private fastcc i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i39, label %common.ret

i39:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i47:                                              ; preds = %"$apply1.4.exit"
  %head9 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

i58:                                              ; preds = %"$apply1.4.exit.thread", %"$apply1.4.exit"
  %tail29 = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

common.ret:                                       ; preds = %prologue, %i39, %cont, %i47, %cont12, %cont16, %i58, %cont32, %cont36, %cont20
  %common.ret.op = phi i64 [ %call39, %cont36 ], [ %spec.select, %cont20 ], [ 0, %cont32 ], [ 0, %i58 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %i47 ], [ 0, %cont ], [ 0, %i39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i39
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.4.exit.thread"

i23.i:                                            ; preds = %cont.i
  %cmp1.i = icmp ugt i64 %head, 4
  %cmpw2.i = zext i1 %cmp1.i to i64
  br label %"$apply1.4.exit"

i28.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %"$apply1.4.exit", label %"$apply1.4.exit.thread"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i23.i, label %i28.i

"$apply1.4.exit.thread":                          ; preds = %cont4, %i28.i
  tail call void @rt_leave(ptr %0)
  br label %i58

"$apply1.4.exit":                                 ; preds = %i28.i, %i23.i
  %common.ret.op.i = phi i64 [ %cmpw2.i, %i23.i ], [ %head3.i, %i28.i ]
  tail call void @rt_leave(ptr %0)
  %jz7 = icmp eq i64 %common.ret.op.i, 0
  br i1 %jz7, label %i58, label %i47

cont12:                                           ; preds = %i47
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %call23 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head9, i64 %call23)
  %guard25 = tail call i64 @rt_faulted(ptr %0)
  %trip26.not = icmp eq i64 %guard25, 0
  %spec.select = select i1 %trip26.not, i64 %cons, i64 0
  br label %common.ret

cont32:                                           ; preds = %i58
  %guard34 = tail call i64 @rt_enter(ptr %0)
  %trip35.not = icmp eq i64 %guard34, 0
  br i1 %trip35.not, label %cont36, label %common.ret

cont36:                                           ; preds = %cont32
  %call39 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail29, i64 %2)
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

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont19, %cont22
  %common.ret.op = phi i64 [ %call24, %cont22 ], [ 0, %cont19 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont16
  %call = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %cons13, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call24 = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$list_len.0"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i7, %cont, %cont4
  %common.ret.op = phi i64 [ %sadd, %cont4 ], [ 0, %cont ], [ 0, %i7 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %call, i64 1)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i39, label %common.ret

i39:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i47:                                              ; preds = %"$apply1.4.exit"
  %head9 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

i58:                                              ; preds = %"$apply1.4.exit.thread", %"$apply1.4.exit"
  %tail29 = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

common.ret:                                       ; preds = %prologue, %i39, %cont, %i47, %cont12, %cont16, %i58, %cont32, %cont36, %cont20
  %common.ret.op = phi i64 [ %call39, %cont36 ], [ %spec.select, %cont20 ], [ 0, %cont32 ], [ 0, %i58 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %i47 ], [ 0, %cont ], [ 0, %i39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i39
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.4.exit.thread"

i23.i:                                            ; preds = %cont.i
  %cmp1.i = icmp ugt i64 %head, 4
  %cmpw2.i = zext i1 %cmp1.i to i64
  br label %"$apply1.4.exit"

i28.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %"$apply1.4.exit", label %"$apply1.4.exit.thread"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i23.i, label %i28.i

"$apply1.4.exit.thread":                          ; preds = %cont4, %i28.i
  tail call void @rt_leave(ptr %0)
  br label %i58

"$apply1.4.exit":                                 ; preds = %i28.i, %i23.i
  %common.ret.op.i = phi i64 [ %cmpw2.i, %i23.i ], [ %head3.i, %i28.i ]
  tail call void @rt_leave(ptr %0)
  %jz7 = icmp eq i64 %common.ret.op.i, 0
  br i1 %jz7, label %i58, label %i47

cont12:                                           ; preds = %i47
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %call23 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head9, i64 %call23)
  %guard25 = tail call i64 @rt_faulted(ptr %0)
  %trip26.not = icmp eq i64 %guard25, 0
  %spec.select = select i1 %trip26.not, i64 %cons, i64 0
  br label %common.ret

cont32:                                           ; preds = %i58
  %guard34 = tail call i64 @rt_enter(ptr %0)
  %trip35.not = icmp eq i64 %guard34, 0
  br i1 %trip35.not, label %cont36, label %common.ret

cont36:                                           ; preds = %cont32
  %call39 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail29, i64 %2)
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

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont19, %cont22
  %common.ret.op = phi i64 [ %call24, %cont22 ], [ 0, %cont19 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont16
  %call = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %cons13, i64 %cons)
  tail call void @rt_leave(ptr %0)
  %guard20 = tail call i64 @rt_enter(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %cont22, label %common.ret

cont22:                                           ; preds = %cont19
  %call24 = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$list_len.0"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i7, label %common.ret

i7:                                               ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i7, %cont, %cont4
  %common.ret.op = phi i64 [ %sadd, %cont4 ], [ 0, %cont ], [ 0, %i7 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i7
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$list_len.0"(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %call, i64 1)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i39, label %common.ret

i39:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i47:                                              ; preds = %"$apply1.4.exit"
  %head9 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

i58.critedge:                                     ; preds = %cont4
  tail call void @rt_leave(ptr %0)
  br label %i58

i58:                                              ; preds = %i58.critedge, %"$apply1.4.exit"
  %tail29 = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

common.ret:                                       ; preds = %prologue, %i39, %cont, %i47, %cont12, %cont16, %i58, %cont32, %cont36, %cont20
  %common.ret.op = phi i64 [ %call39, %cont36 ], [ %spec.select, %cont20 ], [ 0, %cont32 ], [ 0, %i58 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %i47 ], [ 0, %cont ], [ 0, %i39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i39
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %i58.critedge

i23.i:                                            ; preds = %cont.i
  %cmp1.i = icmp ult i64 %head, 5
  br label %"$apply1.4.exit"

i28.i:                                            ; preds = %cont.i
  %head3.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp ne i64 %guard4.i, 0
  %3 = icmp eq i64 %head3.i, 0
  %4 = select i1 %trip5.not.i, i1 true, i1 %3
  br label %"$apply1.4.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i23.i, label %i28.i

"$apply1.4.exit":                                 ; preds = %i28.i, %i23.i
  %common.ret.op.i = phi i1 [ %cmp1.i, %i23.i ], [ %4, %i28.i ]
  tail call void @rt_leave(ptr %0)
  br i1 %common.ret.op.i, label %i58, label %i47

cont12:                                           ; preds = %i47
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %call23 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head9, i64 %call23)
  %guard25 = tail call i64 @rt_faulted(ptr %0)
  %trip26.not = icmp eq i64 %guard25, 0
  %spec.select = select i1 %trip26.not, i64 %cons, i64 0
  br label %common.ret

cont32:                                           ; preds = %i58
  %guard34 = tail call i64 @rt_enter(ptr %0)
  %trip35.not = icmp eq i64 %guard34, 0
  br i1 %trip35.not, label %cont36, label %common.ret

cont36:                                           ; preds = %cont32
  %call39 = tail call fastcc i64 @"$list_filter.8"(ptr %0, i64 %tail29, i64 %2)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
