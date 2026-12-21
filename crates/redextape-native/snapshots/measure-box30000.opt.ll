;; measure-box30000
;; source:
;;   fn build(n) { if n == 0 { 0 } else { let mut v = n; let get = |x| v + x; v = v + 1; get(0) + build(n - 1) } } build(30000)
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

declare i64 @rt_box(ptr, i64) local_unnamed_addr

declare i64 @rt_box_get(ptr, i64) local_unnamed_addr

declare void @rt_box_set(ptr, i64, i64) local_unnamed_addr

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

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @build.4(ptr %0, i64 30000)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i8:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i18:                                              ; preds = %cont
  %head14 = tail call i64 @rt_head(ptr %0, i64 0)
  br label %common.ret.sink.split

common.ret.sink.split:                            ; preds = %i18, %cont8
  %boxget.sink = phi i64 [ %boxget, %cont8 ], [ %head14, %i18 ]
  %guard9 = tail call i64 @rt_faulted(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  %spec.select19 = select i1 %trip10.not, i64 %boxget.sink, i64 0
  br label %common.ret

common.ret:                                       ; preds = %common.ret.sink.split, %prologue, %i8, %cont4
  %common.ret.op = phi i64 [ 0, %i8 ], [ 0, %cont4 ], [ 0, %prologue ], [ %spec.select19, %common.ret.sink.split ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i8, label %i18

cont4:                                            ; preds = %i8
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %head5)
  br label %common.ret.sink.split
}

define private fastcc i64 @build.4(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i29

i29:                                              ; preds = %prologue
  %box = tail call i64 @rt_box(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %i29, %cont, %cont4, %cont8, %trap, %cont14, %cont18, %trap26, %cont27, %trap38
  %common.ret.op = phi i64 [ 0, %i29 ], [ 0, %trap38 ], [ 0, %cont27 ], [ 0, %trap26 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ %res36, %cont39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i29
  %cons = tail call i64 @rt_cons(ptr %0, i64 %box, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %box)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %boxget, i64 1)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

trap:                                             ; preds = %cont13
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %cont13
  %res = extractvalue { i64, i1 } %addo, 0
  tail call void @rt_box_set(ptr %0, i64 %box, i64 %res)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %guard19 = tail call i64 @rt_enter(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont18
  %call = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res24 = extractvalue { i64, i1 } %subo, 0
  %ovf25 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont21
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont21
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont27
  %call33 = tail call fastcc i64 @build.4(ptr %0, i64 %res24)
  tail call void @rt_leave(ptr %0)
  %addo35 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call33)
  %ovf37 = extractvalue { i64, i1 } %addo35, 1
  br i1 %ovf37, label %trap38, label %cont39

trap38:                                           ; preds = %cont31
  %trap40 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont39:                                           ; preds = %cont31
  %res36 = extractvalue { i64, i1 } %addo35, 0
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

declare i64 @rt_box(ptr, i64) local_unnamed_addr

declare i64 @rt_box_get(ptr, i64) local_unnamed_addr

declare void @rt_box_set(ptr, i64, i64) local_unnamed_addr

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

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @build.4(ptr %0, i64 30000)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i8:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i18:                                              ; preds = %cont
  %head14 = tail call i64 @rt_head(ptr %0, i64 0)
  br label %common.ret.sink.split

common.ret.sink.split:                            ; preds = %i18, %cont8
  %boxget.sink = phi i64 [ %boxget, %cont8 ], [ %head14, %i18 ]
  %guard9 = tail call i64 @rt_faulted(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  %spec.select19 = select i1 %trip10.not, i64 %boxget.sink, i64 0
  br label %common.ret

common.ret:                                       ; preds = %common.ret.sink.split, %prologue, %i8, %cont4
  %common.ret.op = phi i64 [ 0, %i8 ], [ 0, %cont4 ], [ 0, %prologue ], [ %spec.select19, %common.ret.sink.split ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i8, label %i18

cont4:                                            ; preds = %i8
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %head5)
  br label %common.ret.sink.split
}

define private fastcc i64 @build.4(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i29

i29:                                              ; preds = %prologue
  %box = tail call i64 @rt_box(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %i29, %cont, %cont4, %cont8, %trap, %cont14, %cont18, %trap26, %cont27, %trap38
  %common.ret.op = phi i64 [ 0, %i29 ], [ 0, %trap38 ], [ 0, %cont27 ], [ 0, %trap26 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ %res36, %cont39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i29
  %cons = tail call i64 @rt_cons(ptr %0, i64 %box, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %box)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %boxget, i64 1)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

trap:                                             ; preds = %cont13
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %cont13
  %res = extractvalue { i64, i1 } %addo, 0
  tail call void @rt_box_set(ptr %0, i64 %box, i64 %res)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %guard19 = tail call i64 @rt_enter(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont18
  %call = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res24 = extractvalue { i64, i1 } %subo, 0
  %ovf25 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont21
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont21
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont27
  %call33 = tail call fastcc i64 @build.4(ptr %0, i64 %res24)
  tail call void @rt_leave(ptr %0)
  %addo35 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call33)
  %ovf37 = extractvalue { i64, i1 } %addo35, 1
  br i1 %ovf37, label %trap38, label %cont39

trap38:                                           ; preds = %cont31
  %trap40 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont39:                                           ; preds = %cont31
  %res36 = extractvalue { i64, i1 } %addo35, 0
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

declare i64 @rt_box(ptr, i64) local_unnamed_addr

declare i64 @rt_box_get(ptr, i64) local_unnamed_addr

declare void @rt_box_set(ptr, i64, i64) local_unnamed_addr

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

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @build.4(ptr %0, i64 30000)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i8:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i18:                                              ; preds = %cont
  %head14 = tail call i64 @rt_head(ptr %0, i64 0)
  br label %common.ret.sink.split

common.ret.sink.split:                            ; preds = %i18, %cont8
  %boxget.sink = phi i64 [ %boxget, %cont8 ], [ %head14, %i18 ]
  %guard9 = tail call i64 @rt_faulted(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  %spec.select19 = select i1 %trip10.not, i64 %boxget.sink, i64 0
  br label %common.ret

common.ret:                                       ; preds = %common.ret.sink.split, %prologue, %i8, %cont4
  %common.ret.op = phi i64 [ 0, %i8 ], [ 0, %cont4 ], [ 0, %prologue ], [ %spec.select19, %common.ret.sink.split ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i8, label %i18

cont4:                                            ; preds = %i8
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %head5)
  br label %common.ret.sink.split
}

define private fastcc i64 @build.4(ptr %0, i64 %1) unnamed_addr {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i29

i29:                                              ; preds = %prologue
  %box = tail call i64 @rt_box(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %i29, %cont, %cont4, %cont8, %trap, %cont14, %cont18, %trap26, %cont27, %trap38
  %common.ret.op = phi i64 [ 0, %i29 ], [ 0, %trap38 ], [ 0, %cont27 ], [ 0, %trap26 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ %res36, %cont39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i29
  %cons = tail call i64 @rt_cons(ptr %0, i64 %box, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %box)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %boxget, i64 1)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

trap:                                             ; preds = %cont13
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %cont13
  %res = extractvalue { i64, i1 } %addo, 0
  tail call void @rt_box_set(ptr %0, i64 %box, i64 %res)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %guard19 = tail call i64 @rt_enter(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont18
  %call = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res24 = extractvalue { i64, i1 } %subo, 0
  %ovf25 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont21
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont21
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont27
  %call33 = tail call fastcc i64 @build.4(ptr %0, i64 %res24)
  tail call void @rt_leave(ptr %0)
  %addo35 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call33)
  %ovf37 = extractvalue { i64, i1 } %addo35, 1
  br i1 %ovf37, label %trap38, label %cont39

trap38:                                           ; preds = %cont31
  %trap40 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont39:                                           ; preds = %cont31
  %res36 = extractvalue { i64, i1 } %addo35, 0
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

declare i64 @rt_box(ptr, i64) local_unnamed_addr

declare i64 @rt_box_get(ptr, i64) local_unnamed_addr

declare void @rt_box_set(ptr, i64, i64) local_unnamed_addr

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

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @build.4(ptr %0, i64 30000)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$apply1.0"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i8:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i18:                                              ; preds = %cont
  %head14 = tail call i64 @rt_head(ptr %0, i64 0)
  br label %common.ret.sink.split

common.ret.sink.split:                            ; preds = %i18, %cont8
  %boxget.sink = phi i64 [ %boxget, %cont8 ], [ %head14, %i18 ]
  %guard9 = tail call i64 @rt_faulted(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  %spec.select19 = select i1 %trip10.not, i64 %boxget.sink, i64 0
  br label %common.ret

common.ret:                                       ; preds = %common.ret.sink.split, %prologue, %i8, %cont4
  %common.ret.op = phi i64 [ 0, %i8 ], [ 0, %cont4 ], [ 0, %prologue ], [ %spec.select19, %common.ret.sink.split ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i8, label %i18

cont4:                                            ; preds = %i8
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %head5)
  br label %common.ret.sink.split
}

; Function Attrs: optsize
define private fastcc i64 @build.4(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i29

i29:                                              ; preds = %prologue
  %box = tail call i64 @rt_box(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %i29, %cont, %cont4, %cont8, %trap, %cont14, %cont18, %trap26, %cont27, %trap38
  %common.ret.op = phi i64 [ 0, %i29 ], [ 0, %trap38 ], [ 0, %cont27 ], [ 0, %trap26 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ %res36, %cont39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i29
  %cons = tail call i64 @rt_cons(ptr %0, i64 %box, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %box)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %boxget, i64 1)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

trap:                                             ; preds = %cont13
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %cont13
  %res = extractvalue { i64, i1 } %addo, 0
  tail call void @rt_box_set(ptr %0, i64 %box, i64 %res)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %guard19 = tail call i64 @rt_enter(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont18
  %call = tail call fastcc i64 @"$apply1.0"(ptr %0, i64 %cons5)
  tail call void @rt_leave(ptr %0)
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res24 = extractvalue { i64, i1 } %subo, 0
  %ovf25 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %cont21
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %cont21
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont27
  %call33 = tail call fastcc i64 @build.4(ptr %0, i64 %res24)
  tail call void @rt_leave(ptr %0)
  %addo35 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %call, i64 %call33)
  %ovf37 = extractvalue { i64, i1 } %addo35, 1
  br i1 %ovf37, label %trap38, label %cont39

trap38:                                           ; preds = %cont31
  %trap40 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont39:                                           ; preds = %cont31
  %res36 = extractvalue { i64, i1 } %addo35, 0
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

declare i64 @rt_box(ptr, i64) local_unnamed_addr

declare i64 @rt_box_get(ptr, i64) local_unnamed_addr

declare void @rt_box_set(ptr, i64, i64) local_unnamed_addr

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

common.ret:                                       ; preds = %prologue, %cont
  %common.ret.op = phi i64 [ %call, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %call = tail call fastcc i64 @build.4(ptr %0, i64 30000)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @build.4(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %cmp.not = icmp eq i64 %1, 0
  br i1 %cmp.not, label %common.ret, label %i29

i29:                                              ; preds = %prologue
  %box = tail call i64 @rt_box(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %i29, %cont, %cont4, %cont8, %trap, %cont14, %cont18, %trap26, %cont27, %trap38
  %common.ret.op = phi i64 [ 0, %i29 ], [ 0, %trap38 ], [ 0, %cont27 ], [ 0, %trap26 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ %res36, %cont39 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i29
  %cons = tail call i64 @rt_cons(ptr %0, i64 %box, i64 0)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %boxget = tail call i64 @rt_box_get(ptr %0, i64 %box)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %boxget, i64 1)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

trap:                                             ; preds = %cont13
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %cont13
  %res = extractvalue { i64, i1 } %addo, 0
  tail call void @rt_box_set(ptr %0, i64 %box, i64 %res)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %guard19 = tail call i64 @rt_enter(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

cont21:                                           ; preds = %cont18
  %head.i = tail call i64 @rt_head(ptr %0, i64 %cons5)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %cons5)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$apply1.0.exit"

i18.i:                                            ; preds = %cont.i
  %head14.i = tail call i64 @rt_head(ptr %0, i64 0)
  br label %common.ret.sink.split.i

common.ret.sink.split.i:                          ; preds = %cont8.i, %i18.i
  %boxget.sink.i = phi i64 [ %boxget.i, %cont8.i ], [ %head14.i, %i18.i ]
  %guard9.i = tail call i64 @rt_faulted(ptr %0)
  %trip10.not.i = icmp eq i64 %guard9.i, 0
  %spec.select19.i = select i1 %trip10.not.i, i64 %boxget.sink.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont21
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i18.i

cont4.i:                                          ; preds = %i8.i
  %head5.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %cont8.i, label %"$apply1.0.exit"

cont8.i:                                          ; preds = %cont4.i
  %boxget.i = tail call i64 @rt_box_get(ptr %0, i64 %head5.i)
  br label %common.ret.sink.split.i

"$apply1.0.exit":                                 ; preds = %cont21, %i8.i, %common.ret.sink.split.i, %cont4.i
  %common.ret.op.i = phi i64 [ 0, %i8.i ], [ 0, %cont4.i ], [ 0, %cont21 ], [ %spec.select19.i, %common.ret.sink.split.i ]
  tail call void @rt_leave(ptr %0)
  %subo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %1, i64 -1)
  %res24 = extractvalue { i64, i1 } %subo, 0
  %ovf25 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf25, label %trap26, label %cont27

trap26:                                           ; preds = %"$apply1.0.exit"
  %trap28 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont27:                                           ; preds = %"$apply1.0.exit"
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont27
  %call33 = tail call fastcc i64 @build.4(ptr %0, i64 %res24)
  tail call void @rt_leave(ptr %0)
  %addo35 = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %common.ret.op.i, i64 %call33)
  %ovf37 = extractvalue { i64, i1 } %addo35, 1
  br i1 %ovf37, label %trap38, label %cont39

trap38:                                           ; preds = %cont31
  %trap40 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont39:                                           ; preds = %cont31
  %res36 = extractvalue { i64, i1 } %addo35, 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
