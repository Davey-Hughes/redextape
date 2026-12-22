;; example-box-span
;; source:
;;   struct Point {
;;       x: Int,
;;       y: Int,
;;   }
;;
;;   fn span(pts: List<Point>) -> Int {
;;       let mut lo = head(pts).x;
;;       let mut hi = lo;
;;       for p in pts.skip(1) {
;;           lo = if p.x < lo {
;;               p.x
;;           } else {
;;               lo
;;           };
;;           hi = if p.x > hi {
;;               p.x
;;           } else {
;;               hi
;;           };
;;       }
;;       hi - lo
;;   }
;;
;;   span([Point { x: 5, y: 1 }, Point { x: 2, y: 4 }, Point { x: 9, y: 3 }])
;; ==== O1 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64) local_unnamed_addr

declare i64 @rt_head(ptr, i64) local_unnamed_addr

declare i64 @rt_tail(ptr, i64) local_unnamed_addr

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont32, %cont35
  %common.ret.op = phi i64 [ %call, %cont35 ], [ 0, %cont32 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 9, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons17, i64 0)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 %cons9, i64 %cons21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons29 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons25)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

cont32:                                           ; preds = %cont28
  %guard33 = tail call i64 @rt_enter(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont32
  %call = tail call fastcc i64 @span.8(ptr %0, i64 %cons29)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @span.8(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i42:                                              ; preds = %cont43, %"$list_skip.0.exit"
  %r1.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r1.1, %cont43 ]
  %r4.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r4.1, %cont43 ]
  %r6.0 = phi i64 [ %common.ret.op.i, %"$list_skip.0.exit" ], [ %tail, %cont43 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r6.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i49, label %i74

i49:                                              ; preds = %i42
  %head12 = tail call i64 @rt_head(ptr %0, i64 %r6.0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i56:                                              ; preds = %cont19
  %head23 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i59, label %common.ret

i59:                                              ; preds = %i56, %cont19
  %r1.1 = phi i64 [ %r1.0, %cont19 ], [ %head23, %i56 ]
  %head28 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

i65:                                              ; preds = %cont31
  %head36 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %i68, label %common.ret

i68:                                              ; preds = %i65, %cont31
  %r4.1 = phi i64 [ %r4.0, %cont31 ], [ %head36, %i65 ]
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r6.0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i74:                                              ; preds = %i42
  %subo = tail call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r4.0, i64 %r1.0)
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont49

common.ret:                                       ; preds = %i49, %cont15, %i56, %i59, %i65, %i68, %cont43, %prologue, %cont, %cont4, %trap, %cont49
  %common.ret.op = phi i64 [ %res, %cont49 ], [ 0, %trap ], [ 0, %prologue ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %cont43 ], [ 0, %i68 ], [ 0, %i65 ], [ 0, %i59 ], [ 0, %i56 ], [ 0, %cont15 ], [ 0, %i49 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz1.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz1.not.i, label %i18.i, label %"$list_skip.0.exit"

i18.i:                                            ; preds = %cont8
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$list_skip.0.exit"

cont.i:                                           ; preds = %i18.i
  %guard5.i = tail call i64 @rt_tick(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  %spec.select.i = select i1 %trip6.not.i, i64 %tail.i, i64 0
  br label %"$list_skip.0.exit"

"$list_skip.0.exit":                              ; preds = %cont8, %i18.i, %cont.i
  %common.ret.op.i = phi i64 [ 0, %i18.i ], [ %spec.select.i, %cont.i ], [ %1, %cont8 ]
  tail call void @rt_leave(ptr %0)
  br label %i42

cont15:                                           ; preds = %i49
  %head16 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %cmp.not = icmp slt i64 %head16, %r1.0
  br i1 %cmp.not, label %i56, label %i59

cont31:                                           ; preds = %i59
  %cmp32.not = icmp sgt i64 %head28, %r4.0
  br i1 %cmp32.not, label %i65, label %i68

cont43:                                           ; preds = %i68
  %guard44 = tail call i64 @rt_tick(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %i42, label %common.ret

trap:                                             ; preds = %i74
  %trap50 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont49:                                           ; preds = %i74
  %res = extractvalue { i64, i1 } %subo, 0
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

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont32, %cont35
  %common.ret.op = phi i64 [ %call, %cont35 ], [ 0, %cont32 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 9, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons17, i64 0)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 %cons9, i64 %cons21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons29 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons25)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

cont32:                                           ; preds = %cont28
  %guard33 = tail call i64 @rt_enter(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont32
  %call = tail call fastcc i64 @span.8(ptr %0, i64 %cons29)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @span.8(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i42:                                              ; preds = %cont43, %"$list_skip.0.exit"
  %r1.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r1.1, %cont43 ]
  %r4.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r4.1, %cont43 ]
  %r6.0 = phi i64 [ %common.ret.op.i, %"$list_skip.0.exit" ], [ %tail, %cont43 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r6.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i49, label %i74

i49:                                              ; preds = %i42
  %head12 = tail call i64 @rt_head(ptr %0, i64 %r6.0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i56:                                              ; preds = %cont19
  %head23 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i59, label %common.ret

i59:                                              ; preds = %i56, %cont19
  %r1.1 = phi i64 [ %r1.0, %cont19 ], [ %head23, %i56 ]
  %head28 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

i65:                                              ; preds = %cont31
  %head36 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %i68, label %common.ret

i68:                                              ; preds = %i65, %cont31
  %r4.1 = phi i64 [ %r4.0, %cont31 ], [ %head36, %i65 ]
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r6.0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i74:                                              ; preds = %i42
  %subo = tail call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r4.0, i64 %r1.0)
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont49

common.ret:                                       ; preds = %i49, %cont15, %i56, %i59, %i65, %i68, %cont43, %prologue, %cont, %cont4, %trap, %cont49
  %common.ret.op = phi i64 [ %res, %cont49 ], [ 0, %trap ], [ 0, %prologue ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %cont43 ], [ 0, %i68 ], [ 0, %i65 ], [ 0, %i59 ], [ 0, %i56 ], [ 0, %cont15 ], [ 0, %i49 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz1.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz1.not.i, label %i18.i, label %"$list_skip.0.exit"

i18.i:                                            ; preds = %cont8
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$list_skip.0.exit"

cont.i:                                           ; preds = %i18.i
  %guard5.i = tail call i64 @rt_tick(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  %spec.select.i = select i1 %trip6.not.i, i64 %tail.i, i64 0
  br label %"$list_skip.0.exit"

"$list_skip.0.exit":                              ; preds = %cont8, %i18.i, %cont.i
  %common.ret.op.i = phi i64 [ 0, %i18.i ], [ %spec.select.i, %cont.i ], [ %1, %cont8 ]
  tail call void @rt_leave(ptr %0)
  br label %i42

cont15:                                           ; preds = %i49
  %head16 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %cmp.not = icmp slt i64 %head16, %r1.0
  br i1 %cmp.not, label %i56, label %i59

cont31:                                           ; preds = %i59
  %cmp32.not = icmp sgt i64 %head28, %r4.0
  br i1 %cmp32.not, label %i65, label %i68

cont43:                                           ; preds = %i68
  %guard44 = tail call i64 @rt_tick(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %i42, label %common.ret

trap:                                             ; preds = %i74
  %trap50 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont49:                                           ; preds = %i74
  %res = extractvalue { i64, i1 } %subo, 0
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

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont32, %cont35
  %common.ret.op = phi i64 [ %call, %cont35 ], [ 0, %cont32 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 9, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons17, i64 0)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 %cons9, i64 %cons21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons29 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons25)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

cont32:                                           ; preds = %cont28
  %guard33 = tail call i64 @rt_enter(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont32
  %call = tail call fastcc i64 @span.8(ptr %0, i64 %cons29)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @span.8(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i42:                                              ; preds = %cont43, %"$list_skip.0.exit"
  %r1.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r1.1, %cont43 ]
  %r4.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r4.1, %cont43 ]
  %r6.0 = phi i64 [ %common.ret.op.i, %"$list_skip.0.exit" ], [ %tail, %cont43 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r6.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i49, label %i74

i49:                                              ; preds = %i42
  %head12 = tail call i64 @rt_head(ptr %0, i64 %r6.0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i56:                                              ; preds = %cont19
  %head23 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i59, label %common.ret

i59:                                              ; preds = %i56, %cont19
  %r1.1 = phi i64 [ %r1.0, %cont19 ], [ %head23, %i56 ]
  %head28 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

i65:                                              ; preds = %cont31
  %head36 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %i68, label %common.ret

i68:                                              ; preds = %i65, %cont31
  %r4.1 = phi i64 [ %r4.0, %cont31 ], [ %head36, %i65 ]
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r6.0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i74:                                              ; preds = %i42
  %subo = tail call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r4.0, i64 %r1.0)
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont49

common.ret:                                       ; preds = %i49, %cont15, %i56, %i59, %i65, %i68, %cont43, %prologue, %cont, %cont4, %trap, %cont49
  %common.ret.op = phi i64 [ %res, %cont49 ], [ 0, %trap ], [ 0, %prologue ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %cont43 ], [ 0, %i68 ], [ 0, %i65 ], [ 0, %i59 ], [ 0, %i56 ], [ 0, %cont15 ], [ 0, %i49 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz1.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz1.not.i, label %i18.i, label %"$list_skip.0.exit"

i18.i:                                            ; preds = %cont8
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$list_skip.0.exit"

cont.i:                                           ; preds = %i18.i
  %guard5.i = tail call i64 @rt_tick(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  %spec.select.i = select i1 %trip6.not.i, i64 %tail.i, i64 0
  br label %"$list_skip.0.exit"

"$list_skip.0.exit":                              ; preds = %cont8, %i18.i, %cont.i
  %common.ret.op.i = phi i64 [ 0, %i18.i ], [ %spec.select.i, %cont.i ], [ %1, %cont8 ]
  tail call void @rt_leave(ptr %0)
  br label %i42

cont15:                                           ; preds = %i49
  %head16 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %cmp.not = icmp slt i64 %head16, %r1.0
  br i1 %cmp.not, label %i56, label %i59

cont31:                                           ; preds = %i59
  %cmp32.not = icmp sgt i64 %head28, %r4.0
  br i1 %cmp32.not, label %i65, label %i68

cont43:                                           ; preds = %i68
  %guard44 = tail call i64 @rt_tick(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %i42, label %common.ret

trap:                                             ; preds = %i74
  %trap50 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont49:                                           ; preds = %i74
  %res = extractvalue { i64, i1 } %subo, 0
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

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont32, %cont35
  %common.ret.op = phi i64 [ %call, %cont35 ], [ 0, %cont32 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 9, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons17, i64 0)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 %cons9, i64 %cons21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons29 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons25)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

cont32:                                           ; preds = %cont28
  %guard33 = tail call i64 @rt_enter(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont32
  %call = tail call fastcc i64 @span.8(ptr %0, i64 %cons29)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @span.8(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i42:                                              ; preds = %cont43, %"$list_skip.0.exit"
  %r1.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r1.1, %cont43 ]
  %r4.0 = phi i64 [ %head1, %"$list_skip.0.exit" ], [ %r4.1, %cont43 ]
  %r6.0 = phi i64 [ %common.ret.op.i, %"$list_skip.0.exit" ], [ %tail, %cont43 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r6.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i49, label %i74

i49:                                              ; preds = %i42
  %head12 = tail call i64 @rt_head(ptr %0, i64 %r6.0)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i56:                                              ; preds = %cont19
  %head23 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i59, label %common.ret

i59:                                              ; preds = %i56, %cont19
  %r1.1 = phi i64 [ %r1.0, %cont19 ], [ %head23, %i56 ]
  %head28 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

i65:                                              ; preds = %cont31
  %head36 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %i68, label %common.ret

i68:                                              ; preds = %i65, %cont31
  %r4.1 = phi i64 [ %r4.0, %cont31 ], [ %head36, %i65 ]
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r6.0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i74:                                              ; preds = %i42
  %subo = tail call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r4.0, i64 %r1.0)
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont49

common.ret:                                       ; preds = %i49, %cont15, %i56, %i59, %i65, %i68, %cont43, %prologue, %cont, %cont4, %trap, %cont49
  %common.ret.op = phi i64 [ %res, %cont49 ], [ 0, %trap ], [ 0, %prologue ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %cont43 ], [ 0, %i68 ], [ 0, %i65 ], [ 0, %i59 ], [ 0, %i56 ], [ 0, %cont15 ], [ 0, %i49 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %i9.i, label %common.ret

i9.i:                                             ; preds = %cont4
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz1.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz1.not.i, label %i18.i, label %"$list_skip.0.exit"

i18.i:                                            ; preds = %i9.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$list_skip.0.exit"

cont.i:                                           ; preds = %i18.i
  %guard5.i = tail call i64 @rt_tick(ptr %0)
  %trip6.not.i = icmp eq i64 %guard5.i, 0
  %spec.select = select i1 %trip6.not.i, i64 %tail.i, i64 0
  br label %"$list_skip.0.exit"

"$list_skip.0.exit":                              ; preds = %cont.i, %i9.i, %i18.i
  %common.ret.op.i = phi i64 [ 0, %i18.i ], [ %spec.select, %cont.i ], [ %1, %i9.i ]
  tail call void @rt_leave(ptr %0)
  br label %i42

cont15:                                           ; preds = %i49
  %head16 = tail call i64 @rt_head(ptr %0, i64 %head12)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %cmp.not = icmp slt i64 %head16, %r1.0
  br i1 %cmp.not, label %i56, label %i59

cont31:                                           ; preds = %i59
  %cmp32.not = icmp sgt i64 %head28, %r4.0
  br i1 %cmp32.not, label %i65, label %i68

cont43:                                           ; preds = %i68
  %guard44 = tail call i64 @rt_tick(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %i42, label %common.ret

trap:                                             ; preds = %i74
  %trap50 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont49:                                           ; preds = %i74
  %res = extractvalue { i64, i1 } %subo, 0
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

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont24, %cont28, %cont32, %span.8.exit
  %common.ret.op = phi i64 [ %common.ret.op.i, %span.8.exit ], [ 0, %cont32 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 9, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %cons21 = tail call i64 @rt_cons(ptr %0, i64 %cons17, i64 0)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont20
  %cons25 = tail call i64 @rt_cons(ptr %0, i64 %cons9, i64 %cons21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons29 = tail call i64 @rt_cons(ptr %0, i64 %cons1, i64 %cons25)
  %guard30 = tail call i64 @rt_faulted(ptr %0)
  %trip31.not = icmp eq i64 %guard30, 0
  br i1 %trip31.not, label %cont32, label %common.ret

cont32:                                           ; preds = %cont28
  %guard33 = tail call i64 @rt_enter(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont32
  %head.i = tail call i64 @rt_head(ptr %0, i64 %cons29)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %span.8.exit

i42.i:                                            ; preds = %cont43.i, %"$list_skip.0.exit.i"
  %r1.0.i = phi i64 [ %head1.i, %"$list_skip.0.exit.i" ], [ %r1.1.i, %cont43.i ]
  %r4.0.i = phi i64 [ %head1.i, %"$list_skip.0.exit.i" ], [ %r4.1.i, %cont43.i ]
  %r6.0.i = phi i64 [ %common.ret.op.i.i, %"$list_skip.0.exit.i" ], [ %tail.i, %cont43.i ]
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r6.0.i)
  %jz.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.not.i, label %i49.i, label %i74.i

i49.i:                                            ; preds = %i42.i
  %head12.i = tail call i64 @rt_head(ptr %0, i64 %r6.0.i)
  %guard13.i = tail call i64 @rt_faulted(ptr %0)
  %trip14.not.i = icmp eq i64 %guard13.i, 0
  br i1 %trip14.not.i, label %cont15.i, label %span.8.exit

i56.i:                                            ; preds = %cont19.i
  %head23.i = tail call i64 @rt_head(ptr %0, i64 %head12.i)
  %guard24.i = tail call i64 @rt_faulted(ptr %0)
  %trip25.not.i = icmp eq i64 %guard24.i, 0
  br i1 %trip25.not.i, label %i59.i, label %span.8.exit

i59.i:                                            ; preds = %cont19.i, %i56.i
  %r1.1.i = phi i64 [ %r1.0.i, %cont19.i ], [ %head23.i, %i56.i ]
  %head28.i = tail call i64 @rt_head(ptr %0, i64 %head12.i)
  %guard29.i = tail call i64 @rt_faulted(ptr %0)
  %trip30.not.i = icmp eq i64 %guard29.i, 0
  br i1 %trip30.not.i, label %cont31.i, label %span.8.exit

i65.i:                                            ; preds = %cont31.i
  %head36.i = tail call i64 @rt_head(ptr %0, i64 %head12.i)
  %guard37.i = tail call i64 @rt_faulted(ptr %0)
  %trip38.not.i = icmp eq i64 %guard37.i, 0
  br i1 %trip38.not.i, label %i68.i, label %span.8.exit

i68.i:                                            ; preds = %cont31.i, %i65.i
  %r4.1.i = phi i64 [ %r4.0.i, %cont31.i ], [ %head36.i, %i65.i ]
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %r6.0.i)
  %guard41.i = tail call i64 @rt_faulted(ptr %0)
  %trip42.not.i = icmp eq i64 %guard41.i, 0
  br i1 %trip42.not.i, label %cont43.i, label %span.8.exit

i74.i:                                            ; preds = %i42.i
  %subo.i = tail call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r4.0.i, i64 %r1.0.i)
  %ovf.i = extractvalue { i64, i1 } %subo.i, 1
  br i1 %ovf.i, label %trap.i, label %cont49.i

cont.i:                                           ; preds = %cont35
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head.i)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %span.8.exit

cont4.i:                                          ; preds = %cont.i
  %guard6.i = tail call i64 @rt_enter(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %i5.i.i, label %span.8.exit

i5.i.i:                                           ; preds = %cont4.i, %cont.i.i
  %r2.0.i.i = phi i64 [ %tail.i.i, %cont.i.i ], [ %cons29, %cont4.i ]
  %jz.i.i = phi i1 [ true, %cont.i.i ], [ false, %cont4.i ]
  br i1 %jz.i.i, label %"$list_skip.0.exit.i", label %i9.i.i

i9.i.i:                                           ; preds = %i5.i.i
  %isempty.i.i = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0.i.i)
  %jz1.not.i.i = icmp eq i64 %isempty.i.i, 0
  br i1 %jz1.not.i.i, label %i18.i.i, label %"$list_skip.0.exit.i"

i18.i.i:                                          ; preds = %i9.i.i
  %tail.i.i = tail call i64 @rt_tail(ptr %0, i64 %r2.0.i.i)
  %guard.i.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i.i = icmp eq i64 %guard.i.i, 0
  br i1 %trip.not.i.i, label %cont.i.i, label %"$list_skip.0.exit.i"

cont.i.i:                                         ; preds = %i18.i.i
  %guard5.i.i = tail call i64 @rt_tick(ptr %0)
  %trip6.not.i.i = icmp eq i64 %guard5.i.i, 0
  br i1 %trip6.not.i.i, label %i5.i.i, label %"$list_skip.0.exit.i"

"$list_skip.0.exit.i":                            ; preds = %cont.i.i, %i18.i.i, %i9.i.i, %i5.i.i
  %common.ret.op.i.i = phi i64 [ 0, %i18.i.i ], [ 0, %cont.i.i ], [ %r2.0.i.i, %i5.i.i ], [ %r2.0.i.i, %i9.i.i ]
  tail call void @rt_leave(ptr %0)
  br label %i42.i

cont15.i:                                         ; preds = %i49.i
  %head16.i = tail call i64 @rt_head(ptr %0, i64 %head12.i)
  %guard17.i = tail call i64 @rt_faulted(ptr %0)
  %trip18.not.i = icmp eq i64 %guard17.i, 0
  br i1 %trip18.not.i, label %cont19.i, label %span.8.exit

cont19.i:                                         ; preds = %cont15.i
  %cmp.not.i = icmp slt i64 %head16.i, %r1.0.i
  br i1 %cmp.not.i, label %i56.i, label %i59.i

cont31.i:                                         ; preds = %i59.i
  %cmp32.not.i = icmp sgt i64 %head28.i, %r4.0.i
  br i1 %cmp32.not.i, label %i65.i, label %i68.i

cont43.i:                                         ; preds = %i68.i
  %guard44.i = tail call i64 @rt_tick(ptr %0)
  %trip45.not.i = icmp eq i64 %guard44.i, 0
  br i1 %trip45.not.i, label %i42.i, label %span.8.exit

trap.i:                                           ; preds = %i74.i
  %trap50.i = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %span.8.exit

cont49.i:                                         ; preds = %i74.i
  %res.i = extractvalue { i64, i1 } %subo.i, 0
  br label %span.8.exit

span.8.exit:                                      ; preds = %i49.i, %i56.i, %i59.i, %i65.i, %i68.i, %cont15.i, %cont43.i, %cont35, %cont.i, %cont4.i, %trap.i, %cont49.i
  %common.ret.op.i = phi i64 [ %res.i, %cont49.i ], [ 0, %trap.i ], [ 0, %cont35 ], [ 0, %cont4.i ], [ 0, %cont.i ], [ 0, %cont43.i ], [ 0, %cont15.i ], [ 0, %i68.i ], [ 0, %i65.i ], [ 0, %i59.i ], [ 0, %i56.i ], [ 0, %i49.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
