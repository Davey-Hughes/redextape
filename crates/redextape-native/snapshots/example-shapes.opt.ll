;; example-shapes
;; source:
;;   enum Shape { Square(Int), Rect(Int, Int) }
;;
;;   fn area(s: Shape) -> Int {
;;       match s {
;;           Shape::Square(n) => n * n,
;;           Shape::Rect(w, h) => w * h,
;;       }
;;   }
;;
;;   [Shape::Square(3), Shape::Rect(2, 5)].map(area).sum()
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont31, %cont34
  %common.ret.op = phi i64 [ %call36, %cont34 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 %cons13, i64 0)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons17)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %call = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %cons21, i64 %cons25)
  tail call void @rt_leave(ptr %0)
  %guard32 = tail call i64 @rt_enter(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont31
  %call36 = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i44, label %common.ret32

i44:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret32

common.ret32:                                     ; preds = %cont10, %"$apply1.0.exit", %cont, %i44, %prologue, %cont14
  %common.ret32.op = phi i64 [ %spec.select, %cont14 ], [ 0, %prologue ], [ 0, %i44 ], [ 0, %cont ], [ 0, %"$apply1.0.exit" ], [ 0, %cont10 ]
  ret i64 %common.ret32.op

cont:                                             ; preds = %i44
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret32

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$apply1.0.exit"

i15.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont11.i, label %"$apply1.0.exit"

i22.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont23.i, label %"$apply1.0.exit"

i33.i:                                            ; preds = %cont.i
  %head43.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard44.i = tail call i64 @rt_faulted(ptr %0)
  %trip45.not.i = icmp eq i64 %guard44.i, 0
  %spec.select.i = select i1 %trip45.not.i, i64 %head43.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i33.i

cont4.i:                                          ; preds = %i8.i
  %cmp5.not.i = icmp eq i64 %head1.i, 0
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %head)
  %guard9.i = tail call i64 @rt_faulted(ptr %0)
  %trip10.not.i = icmp eq i64 %guard9.i, 0
  br i1 %cmp5.not.i, label %i15.i, label %i22.i

cont11.i:                                         ; preds = %i15.i
  %head12.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard13.i = tail call i64 @rt_faulted(ptr %0)
  %trip14.not.i = icmp eq i64 %guard13.i, 0
  br i1 %trip14.not.i, label %cont15.i, label %"$apply1.0.exit"

cont15.i:                                         ; preds = %cont11.i
  %mulo.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head12.i, i64 %head12.i)
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont17.i

trap.i:                                           ; preds = %cont15.i
  %trap18.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont17.i:                                         ; preds = %cont15.i
  %res.i = extractvalue { i64, i1 } %mulo.i, 0
  br label %"$apply1.0.exit"

cont23.i:                                         ; preds = %i22.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  br i1 %trip26.not.i, label %cont27.i, label %"$apply1.0.exit"

cont27.i:                                         ; preds = %cont23.i
  %tail29.i = tail call i64 @rt_tail(ptr %0, i64 %tail.i)
  %guard30.i = tail call i64 @rt_faulted(ptr %0)
  %trip31.not.i = icmp eq i64 %guard30.i, 0
  br i1 %trip31.not.i, label %cont32.i, label %"$apply1.0.exit"

cont32.i:                                         ; preds = %cont27.i
  %head33.i = tail call i64 @rt_head(ptr %0, i64 %tail29.i)
  %guard34.i = tail call i64 @rt_faulted(ptr %0)
  %trip35.not.i = icmp eq i64 %guard34.i, 0
  br i1 %trip35.not.i, label %cont36.i, label %"$apply1.0.exit"

cont36.i:                                         ; preds = %cont32.i
  %mulo37.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head24.i, i64 %head33.i)
  %ovf39.i = extractvalue { i64, i1 } %mulo37.i, 1
  br i1 %ovf39.i, label %trap40.i, label %cont41.i

trap40.i:                                         ; preds = %cont36.i
  %trap42.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont41.i:                                         ; preds = %cont36.i
  %res38.i = extractvalue { i64, i1 } %mulo37.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i8.i, %i15.i, %i22.i, %i33.i, %cont11.i, %trap.i, %cont17.i, %cont23.i, %cont27.i, %cont32.i, %trap40.i, %cont41.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i33.i ], [ 0, %trap40.i ], [ 0, %cont32.i ], [ 0, %cont27.i ], [ 0, %cont23.i ], [ 0, %i22.i ], [ 0, %trap.i ], [ 0, %cont11.i ], [ 0, %i15.i ], [ 0, %i8.i ], [ %res38.i, %cont41.i ], [ %res.i, %cont17.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret32

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret32

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret32
}

define private fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i67, label %common.ret

i67:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i67, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i67 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i67
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %tail)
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont31, %cont34
  %common.ret.op = phi i64 [ %call36, %cont34 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 %cons13, i64 0)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons17)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %call = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %cons21, i64 %cons25)
  tail call void @rt_leave(ptr %0)
  %guard32 = tail call i64 @rt_enter(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont31
  %call36 = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i44, label %common.ret

i44:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i44, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i44 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i44
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$apply1.0.exit"

i15.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont11.i, label %"$apply1.0.exit"

i22.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont23.i, label %"$apply1.0.exit"

i33.i:                                            ; preds = %cont.i
  %head43.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard44.i = tail call i64 @rt_faulted(ptr %0)
  %trip45.not.i = icmp eq i64 %guard44.i, 0
  %spec.select.i = select i1 %trip45.not.i, i64 %head43.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i33.i

cont4.i:                                          ; preds = %i8.i
  %cmp5.not.i = icmp eq i64 %head1.i, 0
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %head)
  %guard9.i = tail call i64 @rt_faulted(ptr %0)
  %trip10.not.i = icmp eq i64 %guard9.i, 0
  br i1 %cmp5.not.i, label %i15.i, label %i22.i

cont11.i:                                         ; preds = %i15.i
  %head12.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard13.i = tail call i64 @rt_faulted(ptr %0)
  %trip14.not.i = icmp eq i64 %guard13.i, 0
  br i1 %trip14.not.i, label %cont15.i, label %"$apply1.0.exit"

cont15.i:                                         ; preds = %cont11.i
  %mulo.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head12.i, i64 %head12.i)
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont17.i

trap.i:                                           ; preds = %cont15.i
  %trap18.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont17.i:                                         ; preds = %cont15.i
  %res.i = extractvalue { i64, i1 } %mulo.i, 0
  br label %"$apply1.0.exit"

cont23.i:                                         ; preds = %i22.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  br i1 %trip26.not.i, label %cont27.i, label %"$apply1.0.exit"

cont27.i:                                         ; preds = %cont23.i
  %tail29.i = tail call i64 @rt_tail(ptr %0, i64 %tail.i)
  %guard30.i = tail call i64 @rt_faulted(ptr %0)
  %trip31.not.i = icmp eq i64 %guard30.i, 0
  br i1 %trip31.not.i, label %cont32.i, label %"$apply1.0.exit"

cont32.i:                                         ; preds = %cont27.i
  %head33.i = tail call i64 @rt_head(ptr %0, i64 %tail29.i)
  %guard34.i = tail call i64 @rt_faulted(ptr %0)
  %trip35.not.i = icmp eq i64 %guard34.i, 0
  br i1 %trip35.not.i, label %cont36.i, label %"$apply1.0.exit"

cont36.i:                                         ; preds = %cont32.i
  %mulo37.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head24.i, i64 %head33.i)
  %ovf39.i = extractvalue { i64, i1 } %mulo37.i, 1
  br i1 %ovf39.i, label %trap40.i, label %cont41.i

trap40.i:                                         ; preds = %cont36.i
  %trap42.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont41.i:                                         ; preds = %cont36.i
  %res38.i = extractvalue { i64, i1 } %mulo37.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i8.i, %i15.i, %i22.i, %i33.i, %cont11.i, %trap.i, %cont17.i, %cont23.i, %cont27.i, %cont32.i, %trap40.i, %cont41.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i33.i ], [ 0, %trap40.i ], [ 0, %cont32.i ], [ 0, %cont27.i ], [ 0, %cont23.i ], [ 0, %i22.i ], [ 0, %trap.i ], [ 0, %cont11.i ], [ 0, %i15.i ], [ 0, %i8.i ], [ %res38.i, %cont41.i ], [ %res.i, %cont17.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

define private fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i67, label %common.ret

i67:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i67, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i67 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i67
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %tail)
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont31, %cont34
  %common.ret.op = phi i64 [ %call36, %cont34 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 %cons13, i64 0)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons17)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %call = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %cons21, i64 %cons25)
  tail call void @rt_leave(ptr %0)
  %guard32 = tail call i64 @rt_enter(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont31
  %call36 = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i44, label %common.ret

i44:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i44, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i44 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i44
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$apply1.0.exit"

i15.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont11.i, label %"$apply1.0.exit"

i22.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont23.i, label %"$apply1.0.exit"

i33.i:                                            ; preds = %cont.i
  %head43.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard44.i = tail call i64 @rt_faulted(ptr %0)
  %trip45.not.i = icmp eq i64 %guard44.i, 0
  %spec.select.i = select i1 %trip45.not.i, i64 %head43.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i33.i

cont4.i:                                          ; preds = %i8.i
  %cmp5.not.i = icmp eq i64 %head1.i, 0
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %head)
  %guard9.i = tail call i64 @rt_faulted(ptr %0)
  %trip10.not.i = icmp eq i64 %guard9.i, 0
  br i1 %cmp5.not.i, label %i15.i, label %i22.i

cont11.i:                                         ; preds = %i15.i
  %head12.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard13.i = tail call i64 @rt_faulted(ptr %0)
  %trip14.not.i = icmp eq i64 %guard13.i, 0
  br i1 %trip14.not.i, label %cont15.i, label %"$apply1.0.exit"

cont15.i:                                         ; preds = %cont11.i
  %mulo.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head12.i, i64 %head12.i)
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont17.i

trap.i:                                           ; preds = %cont15.i
  %trap18.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont17.i:                                         ; preds = %cont15.i
  %res.i = extractvalue { i64, i1 } %mulo.i, 0
  br label %"$apply1.0.exit"

cont23.i:                                         ; preds = %i22.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  br i1 %trip26.not.i, label %cont27.i, label %"$apply1.0.exit"

cont27.i:                                         ; preds = %cont23.i
  %tail29.i = tail call i64 @rt_tail(ptr %0, i64 %tail.i)
  %guard30.i = tail call i64 @rt_faulted(ptr %0)
  %trip31.not.i = icmp eq i64 %guard30.i, 0
  br i1 %trip31.not.i, label %cont32.i, label %"$apply1.0.exit"

cont32.i:                                         ; preds = %cont27.i
  %head33.i = tail call i64 @rt_head(ptr %0, i64 %tail29.i)
  %guard34.i = tail call i64 @rt_faulted(ptr %0)
  %trip35.not.i = icmp eq i64 %guard34.i, 0
  br i1 %trip35.not.i, label %cont36.i, label %"$apply1.0.exit"

cont36.i:                                         ; preds = %cont32.i
  %mulo37.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head24.i, i64 %head33.i)
  %ovf39.i = extractvalue { i64, i1 } %mulo37.i, 1
  br i1 %ovf39.i, label %trap40.i, label %cont41.i

trap40.i:                                         ; preds = %cont36.i
  %trap42.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont41.i:                                         ; preds = %cont36.i
  %res38.i = extractvalue { i64, i1 } %mulo37.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i8.i, %i15.i, %i22.i, %i33.i, %cont11.i, %trap.i, %cont17.i, %cont23.i, %cont27.i, %cont32.i, %trap40.i, %cont41.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i33.i ], [ 0, %trap40.i ], [ 0, %cont32.i ], [ 0, %cont27.i ], [ 0, %cont23.i ], [ 0, %i22.i ], [ 0, %trap.i ], [ 0, %cont11.i ], [ 0, %i15.i ], [ 0, %i8.i ], [ %res38.i, %cont41.i ], [ %res.i, %cont17.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

define private fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i67, label %common.ret

i67:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i67, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i67 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i67
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %tail)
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont31, %cont34
  %common.ret.op = phi i64 [ %call36, %cont34 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 %cons13, i64 0)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons17)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %call = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %cons21, i64 %cons25)
  tail call void @rt_leave(ptr %0)
  %guard32 = tail call i64 @rt_enter(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont31
  %call36 = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i44, label %common.ret

i44:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i44, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i44 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i44
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$apply1.0.exit"

i15.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont11.i, label %"$apply1.0.exit"

i22.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont23.i, label %"$apply1.0.exit"

i33.i:                                            ; preds = %cont.i
  %head43.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard44.i = tail call i64 @rt_faulted(ptr %0)
  %trip45.not.i = icmp eq i64 %guard44.i, 0
  %spec.select.i = select i1 %trip45.not.i, i64 %head43.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i33.i

cont4.i:                                          ; preds = %i8.i
  %cmp5.not.i = icmp eq i64 %head1.i, 0
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %head)
  %guard9.i = tail call i64 @rt_faulted(ptr %0)
  %trip10.not.i = icmp eq i64 %guard9.i, 0
  br i1 %cmp5.not.i, label %i15.i, label %i22.i

cont11.i:                                         ; preds = %i15.i
  %head12.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard13.i = tail call i64 @rt_faulted(ptr %0)
  %trip14.not.i = icmp eq i64 %guard13.i, 0
  br i1 %trip14.not.i, label %cont15.i, label %"$apply1.0.exit"

cont15.i:                                         ; preds = %cont11.i
  %mulo.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head12.i, i64 %head12.i)
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont17.i

trap.i:                                           ; preds = %cont15.i
  %trap18.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont17.i:                                         ; preds = %cont15.i
  %res.i = extractvalue { i64, i1 } %mulo.i, 0
  br label %"$apply1.0.exit"

cont23.i:                                         ; preds = %i22.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  br i1 %trip26.not.i, label %cont27.i, label %"$apply1.0.exit"

cont27.i:                                         ; preds = %cont23.i
  %tail29.i = tail call i64 @rt_tail(ptr %0, i64 %tail.i)
  %guard30.i = tail call i64 @rt_faulted(ptr %0)
  %trip31.not.i = icmp eq i64 %guard30.i, 0
  br i1 %trip31.not.i, label %cont32.i, label %"$apply1.0.exit"

cont32.i:                                         ; preds = %cont27.i
  %head33.i = tail call i64 @rt_head(ptr %0, i64 %tail29.i)
  %guard34.i = tail call i64 @rt_faulted(ptr %0)
  %trip35.not.i = icmp eq i64 %guard34.i, 0
  br i1 %trip35.not.i, label %cont36.i, label %"$apply1.0.exit"

cont36.i:                                         ; preds = %cont32.i
  %mulo37.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head24.i, i64 %head33.i)
  %ovf39.i = extractvalue { i64, i1 } %mulo37.i, 1
  br i1 %ovf39.i, label %trap40.i, label %cont41.i

trap40.i:                                         ; preds = %cont36.i
  %trap42.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont41.i:                                         ; preds = %cont36.i
  %res38.i = extractvalue { i64, i1 } %mulo37.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i8.i, %i15.i, %i22.i, %i33.i, %cont11.i, %trap.i, %cont17.i, %cont23.i, %cont27.i, %cont32.i, %trap40.i, %cont41.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i33.i ], [ 0, %trap40.i ], [ 0, %cont32.i ], [ 0, %cont27.i ], [ 0, %cont23.i ], [ 0, %i22.i ], [ 0, %trap.i ], [ 0, %cont11.i ], [ 0, %i15.i ], [ 0, %i8.i ], [ %res38.i, %cont41.i ], [ %res.i, %cont17.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i67, label %common.ret

i67:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i67, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i67 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i67
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %tail)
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont31, %cont34
  %common.ret.op = phi i64 [ %call36, %cont34 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 %cons13, i64 0)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons17)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %guard29 = tail call i64 @rt_enter(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %call = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %cons21, i64 %cons25)
  tail call void @rt_leave(ptr %0)
  %guard32 = tail call i64 @rt_enter(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont31
  %call36 = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i44, label %common.ret

i44:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i44, %cont, %"$apply1.0.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.0.exit" ], [ 0, %cont ], [ 0, %i44 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i44
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.0.exit"

i8.i:                                             ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$apply1.0.exit"

i15.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont11.i, label %"$apply1.0.exit"

i22.i:                                            ; preds = %cont4.i
  br i1 %trip10.not.i, label %cont23.i, label %"$apply1.0.exit"

i33.i:                                            ; preds = %cont.i
  %head43.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard44.i = tail call i64 @rt_faulted(ptr %0)
  %trip45.not.i = icmp eq i64 %guard44.i, 0
  %spec.select.i = select i1 %trip45.not.i, i64 %head43.i, i64 0
  br label %"$apply1.0.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i8.i, label %i33.i

cont4.i:                                          ; preds = %i8.i
  %cmp5.not.i = icmp eq i64 %head1.i, 0
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %head)
  %guard9.i = tail call i64 @rt_faulted(ptr %0)
  %trip10.not.i = icmp eq i64 %guard9.i, 0
  br i1 %cmp5.not.i, label %i15.i, label %i22.i

cont11.i:                                         ; preds = %i15.i
  %head12.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard13.i = tail call i64 @rt_faulted(ptr %0)
  %trip14.not.i = icmp eq i64 %guard13.i, 0
  br i1 %trip14.not.i, label %cont15.i, label %"$apply1.0.exit"

cont15.i:                                         ; preds = %cont11.i
  %mulo.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head12.i, i64 %head12.i)
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont17.i

trap.i:                                           ; preds = %cont15.i
  %trap18.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont17.i:                                         ; preds = %cont15.i
  %res.i = extractvalue { i64, i1 } %mulo.i, 0
  br label %"$apply1.0.exit"

cont23.i:                                         ; preds = %i22.i
  %head24.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard25.i = tail call i64 @rt_faulted(ptr %0)
  %trip26.not.i = icmp eq i64 %guard25.i, 0
  br i1 %trip26.not.i, label %cont27.i, label %"$apply1.0.exit"

cont27.i:                                         ; preds = %cont23.i
  %tail29.i = tail call i64 @rt_tail(ptr %0, i64 %tail.i)
  %guard30.i = tail call i64 @rt_faulted(ptr %0)
  %trip31.not.i = icmp eq i64 %guard30.i, 0
  br i1 %trip31.not.i, label %cont32.i, label %"$apply1.0.exit"

cont32.i:                                         ; preds = %cont27.i
  %head33.i = tail call i64 @rt_head(ptr %0, i64 %tail29.i)
  %guard34.i = tail call i64 @rt_faulted(ptr %0)
  %trip35.not.i = icmp eq i64 %guard34.i, 0
  br i1 %trip35.not.i, label %cont36.i, label %"$apply1.0.exit"

cont36.i:                                         ; preds = %cont32.i
  %mulo37.i = tail call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %head24.i, i64 %head33.i)
  %ovf39.i = extractvalue { i64, i1 } %mulo37.i, 1
  br i1 %ovf39.i, label %trap40.i, label %cont41.i

trap40.i:                                         ; preds = %cont36.i
  %trap42.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %"$apply1.0.exit"

cont41.i:                                         ; preds = %cont36.i
  %res38.i = extractvalue { i64, i1 } %mulo37.i, 0
  br label %"$apply1.0.exit"

"$apply1.0.exit":                                 ; preds = %cont4, %i8.i, %i15.i, %i22.i, %i33.i, %cont11.i, %trap.i, %cont17.i, %cont23.i, %cont27.i, %cont32.i, %trap40.i, %cont41.i
  %common.ret.op.i = phi i64 [ 0, %cont4 ], [ %spec.select.i, %i33.i ], [ 0, %trap40.i ], [ 0, %cont32.i ], [ 0, %cont27.i ], [ 0, %cont23.i ], [ 0, %i22.i ], [ 0, %trap.i ], [ 0, %cont11.i ], [ 0, %i15.i ], [ 0, %i8.i ], [ %res38.i, %cont41.i ], [ %res.i, %cont17.i ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.0.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.6"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i67, label %common.ret

i67:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont10, %prologue, %i67, %cont, %cont5, %trap
  %common.ret.op = phi i64 [ 0, %i67 ], [ 0, %trap ], [ 0, %cont5 ], [ 0, %cont ], [ %res, %cont10 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i67
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @"$list_int_sum.10"(ptr %0, i64 %tail)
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
