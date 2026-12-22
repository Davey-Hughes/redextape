;; example-rect-move
;; source:
;;   struct Rect {
;;       x: Int,
;;       y: Int,
;;       w: Int,
;;       h: Int,
;;   }
;;
;;   fn move_right(r: Rect) -> Rect {
;;       Rect { x: r.x + 2, ..r }
;;   }
;;
;;   let a = move_right(Rect { x: 0, y: 0, w: 2, h: 3 });
;;   ([a, move_right(a)].map(|r| r.x), a == Rect { w: 2, h: 3, x: 2, y: 0 })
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont68, %prologue, %cont, %cont4, %cont8, %cont12, %cont15, %cont19, %cont26, %cont30, %cont34, %cont37, %cont45, %cont49, %cont53, %cont57, %cont60
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont68 ], [ 0, %cont60 ], [ 0, %cont57 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont45 ], [ 0, %cont37 ], [ 0, %cont34 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %guard13 = tail call i64 @rt_enter(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont12
  %call = tail call fastcc i64 @move_right.16(ptr %0, i64 %cons9)
  tail call void @rt_leave(ptr %0)
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %call21 = tail call fastcc i64 @move_right.16(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 %call21, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont19
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %call, i64 %cons23)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont30
  %guard35 = tail call i64 @rt_enter(ptr %0)
  %trip36.not = icmp eq i64 %guard35, 0
  br i1 %trip36.not, label %cont37, label %common.ret

cont37:                                           ; preds = %cont34
  %call39 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %cons27, i64 %cons31)
  tail call void @rt_leave(ptr %0)
  %cons42 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard43 = tail call i64 @rt_faulted(ptr %0)
  %trip44.not = icmp eq i64 %guard43, 0
  br i1 %trip44.not, label %cont45, label %common.ret

cont45:                                           ; preds = %cont37
  %cons46 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons42)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont45
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %cons54 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons50)
  %guard55 = tail call i64 @rt_faulted(ptr %0)
  %trip56.not = icmp eq i64 %guard55, 0
  br i1 %trip56.not, label %cont57, label %common.ret

cont57:                                           ; preds = %cont53
  %guard58 = tail call i64 @rt_enter(ptr %0)
  %trip59.not = icmp eq i64 %guard58, 0
  br i1 %trip59.not, label %cont60, label %common.ret

cont60:                                           ; preds = %cont57
  %call63 = tail call fastcc i64 @"$eq0.0"(ptr %0, i64 %call, i64 %cons54)
  tail call void @rt_leave(ptr %0)
  %cons65 = tail call i64 @rt_cons(ptr %0, i64 %call63, i64 0)
  %guard66 = tail call i64 @rt_faulted(ptr %0)
  %trip67.not = icmp eq i64 %guard66, 0
  br i1 %trip67.not, label %cont68, label %common.ret

cont68:                                           ; preds = %cont60
  %cons69 = tail call i64 @rt_cons(ptr %0, i64 %call39, i64 %cons65)
  %guard70 = tail call i64 @rt_faulted(ptr %0)
  %trip71.not = icmp eq i64 %guard70, 0
  %spec.select = select i1 %trip71.not, i64 %cons69, i64 0
  br label %common.ret
}

define private fastcc range(i64 0, 2) i64 @"$eq0.0"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i9:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

i19:                                              ; preds = %cont17
  %tail26 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

i29:                                              ; preds = %cont38
  %tail47 = tail call i64 @rt_tail(ptr %0, i64 %tail26)
  %guard48 = tail call i64 @rt_faulted(ptr %0)
  %trip49.not = icmp eq i64 %guard48, 0
  br i1 %trip49.not, label %cont50, label %common.ret

common.ret:                                       ; preds = %cont63, %prologue, %cont, %i9, %cont8, %cont13, %cont17, %i19, %cont29, %cont34, %cont38, %i29, %cont50, %cont55, %cont59
  %common.ret.op = phi i64 [ 0, %prologue ], [ 0, %cont59 ], [ 0, %cont55 ], [ 0, %cont50 ], [ 0, %i29 ], [ 0, %cont38 ], [ 0, %cont34 ], [ 0, %cont29 ], [ 0, %i19 ], [ 0, %cont17 ], [ 0, %cont13 ], [ 0, %cont8 ], [ 0, %i9 ], [ 0, %cont ], [ %cmpw65, %cont63 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %cmp.not = icmp eq i64 %head, %head1
  %or.cond = select i1 %trip3.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i9, label %common.ret

cont8:                                            ; preds = %i9
  %tail10 = tail call i64 @rt_tail(ptr %0, i64 %2)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %head14 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont13
  %head18 = tail call i64 @rt_head(ptr %0, i64 %tail10)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %cmp22.not = icmp eq i64 %head14, %head18
  %or.cond72 = select i1 %trip20.not, i1 %cmp22.not, i1 false
  br i1 %or.cond72, label %i19, label %common.ret

cont29:                                           ; preds = %i19
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %tail10)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %head35 = tail call i64 @rt_head(ptr %0, i64 %tail26)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %cont38, label %common.ret

cont38:                                           ; preds = %cont34
  %head39 = tail call i64 @rt_head(ptr %0, i64 %tail31)
  %guard40 = tail call i64 @rt_faulted(ptr %0)
  %trip41.not = icmp eq i64 %guard40, 0
  %cmp43.not = icmp eq i64 %head35, %head39
  %or.cond73 = select i1 %trip41.not, i1 %cmp43.not, i1 false
  br i1 %or.cond73, label %i29, label %common.ret

cont50:                                           ; preds = %i29
  %tail52 = tail call i64 @rt_tail(ptr %0, i64 %tail31)
  %guard53 = tail call i64 @rt_faulted(ptr %0)
  %trip54.not = icmp eq i64 %guard53, 0
  br i1 %trip54.not, label %cont55, label %common.ret

cont55:                                           ; preds = %cont50
  %head56 = tail call i64 @rt_head(ptr %0, i64 %tail47)
  %guard57 = tail call i64 @rt_faulted(ptr %0)
  %trip58.not = icmp eq i64 %guard57, 0
  br i1 %trip58.not, label %cont59, label %common.ret

cont59:                                           ; preds = %cont55
  %head60 = tail call i64 @rt_head(ptr %0, i64 %tail52)
  %guard61 = tail call i64 @rt_faulted(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont59
  %cmp64 = icmp eq i64 %head56, %head60
  %cmpw65 = zext i1 %cmp64 to i64
  br label %common.ret
}

define private fastcc i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i68, label %common.ret32

i68:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret32

common.ret32:                                     ; preds = %cont10, %"$apply1.8.exit", %cont, %i68, %prologue, %cont14
  %common.ret32.op = phi i64 [ %spec.select, %cont14 ], [ 0, %prologue ], [ 0, %i68 ], [ 0, %cont ], [ 0, %"$apply1.8.exit" ], [ 0, %cont10 ]
  ret i64 %common.ret32.op

cont:                                             ; preds = %i68
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret32

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.8.exit"

i53.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %i59.i, label %"$apply1.8.exit"

i57.i:                                            ; preds = %cont.i
  %head5.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %i59.i, label %"$apply1.8.exit"

i59.i:                                            ; preds = %i57.i, %i53.i
  %rr.0.i = phi i64 [ %head5.i, %i57.i ], [ %head1.i, %i53.i ]
  br label %"$apply1.8.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i53.i, label %i57.i

"$apply1.8.exit":                                 ; preds = %cont4, %i53.i, %i57.i, %i59.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i59.i ], [ 0, %i57.i ], [ 0, %i53.i ], [ 0, %cont4 ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret32

cont10:                                           ; preds = %"$apply1.8.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret32

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret32
}

define private fastcc i64 @move_right.16(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %trap, %cont1, %cont6, %cont10, %cont15, %cont19, %cont24, %cont28, %cont31, %cont35
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont39 ], [ 0, %cont35 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %cont6 ], [ 0, %cont1 ], [ 0, %trap ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 2)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

trap:                                             ; preds = %cont
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont1:                                            ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard4 = tail call i64 @rt_faulted(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont1
  %tail7 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont6
  %head12 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %head16 = tail call i64 @rt_head(ptr %0, i64 %tail7)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %tail21 = tail call i64 @rt_tail(ptr %0, i64 %tail7)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont19
  %head25 = tail call i64 @rt_head(ptr %0, i64 %tail21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head25, i64 0)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %cons32 = tail call i64 @rt_cons(ptr %0, i64 %head16, i64 %cons)
  %guard33 = tail call i64 @rt_faulted(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont31
  %cons36 = tail call i64 @rt_cons(ptr %0, i64 %head12, i64 %cons32)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %cont39, label %common.ret

cont39:                                           ; preds = %cont35
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 %res, i64 %cons36)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  %spec.select = select i1 %trip42.not, i64 %cons40, i64 0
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont68, %prologue, %cont, %cont4, %cont8, %cont12, %cont15, %cont19, %cont26, %cont30, %cont34, %cont37, %cont45, %cont49, %cont53, %cont57, %cont60
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont68 ], [ 0, %cont60 ], [ 0, %cont57 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont45 ], [ 0, %cont37 ], [ 0, %cont34 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %guard13 = tail call i64 @rt_enter(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont12
  %call = tail call fastcc i64 @move_right.16(ptr %0, i64 %cons9)
  tail call void @rt_leave(ptr %0)
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %call21 = tail call fastcc i64 @move_right.16(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 %call21, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont19
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %call, i64 %cons23)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont30
  %guard35 = tail call i64 @rt_enter(ptr %0)
  %trip36.not = icmp eq i64 %guard35, 0
  br i1 %trip36.not, label %cont37, label %common.ret

cont37:                                           ; preds = %cont34
  %call39 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %cons27, i64 %cons31)
  tail call void @rt_leave(ptr %0)
  %cons42 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard43 = tail call i64 @rt_faulted(ptr %0)
  %trip44.not = icmp eq i64 %guard43, 0
  br i1 %trip44.not, label %cont45, label %common.ret

cont45:                                           ; preds = %cont37
  %cons46 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons42)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont45
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %cons54 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons50)
  %guard55 = tail call i64 @rt_faulted(ptr %0)
  %trip56.not = icmp eq i64 %guard55, 0
  br i1 %trip56.not, label %cont57, label %common.ret

cont57:                                           ; preds = %cont53
  %guard58 = tail call i64 @rt_enter(ptr %0)
  %trip59.not = icmp eq i64 %guard58, 0
  br i1 %trip59.not, label %cont60, label %common.ret

cont60:                                           ; preds = %cont57
  %call63 = tail call fastcc i64 @"$eq0.0"(ptr %0, i64 %call, i64 %cons54)
  tail call void @rt_leave(ptr %0)
  %cons65 = tail call i64 @rt_cons(ptr %0, i64 %call63, i64 0)
  %guard66 = tail call i64 @rt_faulted(ptr %0)
  %trip67.not = icmp eq i64 %guard66, 0
  br i1 %trip67.not, label %cont68, label %common.ret

cont68:                                           ; preds = %cont60
  %cons69 = tail call i64 @rt_cons(ptr %0, i64 %call39, i64 %cons65)
  %guard70 = tail call i64 @rt_faulted(ptr %0)
  %trip71.not = icmp eq i64 %guard70, 0
  %spec.select = select i1 %trip71.not, i64 %cons69, i64 0
  br label %common.ret
}

define private fastcc range(i64 0, 2) i64 @"$eq0.0"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i9:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

i19:                                              ; preds = %cont17
  %tail26 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

i29:                                              ; preds = %cont38
  %tail47 = tail call i64 @rt_tail(ptr %0, i64 %tail26)
  %guard48 = tail call i64 @rt_faulted(ptr %0)
  %trip49.not = icmp eq i64 %guard48, 0
  br i1 %trip49.not, label %cont50, label %common.ret

common.ret:                                       ; preds = %cont63, %prologue, %cont, %i9, %cont8, %cont13, %cont17, %i19, %cont29, %cont34, %cont38, %i29, %cont50, %cont55, %cont59
  %common.ret.op = phi i64 [ 0, %prologue ], [ 0, %cont59 ], [ 0, %cont55 ], [ 0, %cont50 ], [ 0, %i29 ], [ 0, %cont38 ], [ 0, %cont34 ], [ 0, %cont29 ], [ 0, %i19 ], [ 0, %cont17 ], [ 0, %cont13 ], [ 0, %cont8 ], [ 0, %i9 ], [ 0, %cont ], [ %cmpw65, %cont63 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %cmp.not = icmp eq i64 %head, %head1
  %or.cond = select i1 %trip3.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i9, label %common.ret

cont8:                                            ; preds = %i9
  %tail10 = tail call i64 @rt_tail(ptr %0, i64 %2)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %head14 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont13
  %head18 = tail call i64 @rt_head(ptr %0, i64 %tail10)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %cmp22.not = icmp eq i64 %head14, %head18
  %or.cond72 = select i1 %trip20.not, i1 %cmp22.not, i1 false
  br i1 %or.cond72, label %i19, label %common.ret

cont29:                                           ; preds = %i19
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %tail10)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %head35 = tail call i64 @rt_head(ptr %0, i64 %tail26)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %cont38, label %common.ret

cont38:                                           ; preds = %cont34
  %head39 = tail call i64 @rt_head(ptr %0, i64 %tail31)
  %guard40 = tail call i64 @rt_faulted(ptr %0)
  %trip41.not = icmp eq i64 %guard40, 0
  %cmp43.not = icmp eq i64 %head35, %head39
  %or.cond73 = select i1 %trip41.not, i1 %cmp43.not, i1 false
  br i1 %or.cond73, label %i29, label %common.ret

cont50:                                           ; preds = %i29
  %tail52 = tail call i64 @rt_tail(ptr %0, i64 %tail31)
  %guard53 = tail call i64 @rt_faulted(ptr %0)
  %trip54.not = icmp eq i64 %guard53, 0
  br i1 %trip54.not, label %cont55, label %common.ret

cont55:                                           ; preds = %cont50
  %head56 = tail call i64 @rt_head(ptr %0, i64 %tail47)
  %guard57 = tail call i64 @rt_faulted(ptr %0)
  %trip58.not = icmp eq i64 %guard57, 0
  br i1 %trip58.not, label %cont59, label %common.ret

cont59:                                           ; preds = %cont55
  %head60 = tail call i64 @rt_head(ptr %0, i64 %tail52)
  %guard61 = tail call i64 @rt_faulted(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont59
  %cmp64 = icmp eq i64 %head56, %head60
  %cmpw65 = zext i1 %cmp64 to i64
  br label %common.ret
}

define private fastcc i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i68, label %common.ret

i68:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i68, %cont, %"$apply1.8.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.8.exit" ], [ 0, %cont ], [ 0, %i68 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i68
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.8.exit"

i53.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %i59.i, label %"$apply1.8.exit"

i57.i:                                            ; preds = %cont.i
  %head5.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %i59.i, label %"$apply1.8.exit"

i59.i:                                            ; preds = %i57.i, %i53.i
  %rr.0.i = phi i64 [ %head5.i, %i57.i ], [ %head1.i, %i53.i ]
  br label %"$apply1.8.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i53.i, label %i57.i

"$apply1.8.exit":                                 ; preds = %cont4, %i53.i, %i57.i, %i59.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i59.i ], [ 0, %i57.i ], [ 0, %i53.i ], [ 0, %cont4 ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.8.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

define private fastcc i64 @move_right.16(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %trap, %cont1, %cont6, %cont10, %cont15, %cont19, %cont24, %cont28, %cont31, %cont35
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont39 ], [ 0, %cont35 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %cont6 ], [ 0, %cont1 ], [ 0, %trap ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 2)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

trap:                                             ; preds = %cont
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont1:                                            ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard4 = tail call i64 @rt_faulted(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont1
  %tail7 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont6
  %head12 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %head16 = tail call i64 @rt_head(ptr %0, i64 %tail7)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %tail21 = tail call i64 @rt_tail(ptr %0, i64 %tail7)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont19
  %head25 = tail call i64 @rt_head(ptr %0, i64 %tail21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head25, i64 0)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %cons32 = tail call i64 @rt_cons(ptr %0, i64 %head16, i64 %cons)
  %guard33 = tail call i64 @rt_faulted(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont31
  %cons36 = tail call i64 @rt_cons(ptr %0, i64 %head12, i64 %cons32)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %cont39, label %common.ret

cont39:                                           ; preds = %cont35
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 %res, i64 %cons36)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  %spec.select = select i1 %trip42.not, i64 %cons40, i64 0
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont68, %prologue, %cont, %cont4, %cont8, %cont12, %cont15, %cont19, %cont26, %cont30, %cont34, %cont37, %cont45, %cont49, %cont53, %cont57, %cont60
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont68 ], [ 0, %cont60 ], [ 0, %cont57 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont45 ], [ 0, %cont37 ], [ 0, %cont34 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %guard13 = tail call i64 @rt_enter(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont12
  %call = tail call fastcc i64 @move_right.16(ptr %0, i64 %cons9)
  tail call void @rt_leave(ptr %0)
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %call21 = tail call fastcc i64 @move_right.16(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 %call21, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont19
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %call, i64 %cons23)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont30
  %guard35 = tail call i64 @rt_enter(ptr %0)
  %trip36.not = icmp eq i64 %guard35, 0
  br i1 %trip36.not, label %cont37, label %common.ret

cont37:                                           ; preds = %cont34
  %call39 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %cons27, i64 %cons31)
  tail call void @rt_leave(ptr %0)
  %cons42 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard43 = tail call i64 @rt_faulted(ptr %0)
  %trip44.not = icmp eq i64 %guard43, 0
  br i1 %trip44.not, label %cont45, label %common.ret

cont45:                                           ; preds = %cont37
  %cons46 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons42)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont45
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %cons54 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons50)
  %guard55 = tail call i64 @rt_faulted(ptr %0)
  %trip56.not = icmp eq i64 %guard55, 0
  br i1 %trip56.not, label %cont57, label %common.ret

cont57:                                           ; preds = %cont53
  %guard58 = tail call i64 @rt_enter(ptr %0)
  %trip59.not = icmp eq i64 %guard58, 0
  br i1 %trip59.not, label %cont60, label %common.ret

cont60:                                           ; preds = %cont57
  %call63 = tail call fastcc i64 @"$eq0.0"(ptr %0, i64 %call, i64 %cons54)
  tail call void @rt_leave(ptr %0)
  %cons65 = tail call i64 @rt_cons(ptr %0, i64 %call63, i64 0)
  %guard66 = tail call i64 @rt_faulted(ptr %0)
  %trip67.not = icmp eq i64 %guard66, 0
  br i1 %trip67.not, label %cont68, label %common.ret

cont68:                                           ; preds = %cont60
  %cons69 = tail call i64 @rt_cons(ptr %0, i64 %call39, i64 %cons65)
  %guard70 = tail call i64 @rt_faulted(ptr %0)
  %trip71.not = icmp eq i64 %guard70, 0
  %spec.select = select i1 %trip71.not, i64 %cons69, i64 0
  br label %common.ret
}

define private fastcc range(i64 0, 2) i64 @"$eq0.0"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i9:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

i19:                                              ; preds = %cont17
  %tail26 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

i29:                                              ; preds = %cont38
  %tail47 = tail call i64 @rt_tail(ptr %0, i64 %tail26)
  %guard48 = tail call i64 @rt_faulted(ptr %0)
  %trip49.not = icmp eq i64 %guard48, 0
  br i1 %trip49.not, label %cont50, label %common.ret

common.ret:                                       ; preds = %cont63, %prologue, %cont, %i9, %cont8, %cont13, %cont17, %i19, %cont29, %cont34, %cont38, %i29, %cont50, %cont55, %cont59
  %common.ret.op = phi i64 [ 0, %prologue ], [ 0, %cont59 ], [ 0, %cont55 ], [ 0, %cont50 ], [ 0, %i29 ], [ 0, %cont38 ], [ 0, %cont34 ], [ 0, %cont29 ], [ 0, %i19 ], [ 0, %cont17 ], [ 0, %cont13 ], [ 0, %cont8 ], [ 0, %i9 ], [ 0, %cont ], [ %cmpw65, %cont63 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %cmp.not = icmp eq i64 %head, %head1
  %or.cond = select i1 %trip3.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i9, label %common.ret

cont8:                                            ; preds = %i9
  %tail10 = tail call i64 @rt_tail(ptr %0, i64 %2)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %head14 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont13
  %head18 = tail call i64 @rt_head(ptr %0, i64 %tail10)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %cmp22.not = icmp eq i64 %head14, %head18
  %or.cond72 = select i1 %trip20.not, i1 %cmp22.not, i1 false
  br i1 %or.cond72, label %i19, label %common.ret

cont29:                                           ; preds = %i19
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %tail10)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %head35 = tail call i64 @rt_head(ptr %0, i64 %tail26)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %cont38, label %common.ret

cont38:                                           ; preds = %cont34
  %head39 = tail call i64 @rt_head(ptr %0, i64 %tail31)
  %guard40 = tail call i64 @rt_faulted(ptr %0)
  %trip41.not = icmp eq i64 %guard40, 0
  %cmp43.not = icmp eq i64 %head35, %head39
  %or.cond73 = select i1 %trip41.not, i1 %cmp43.not, i1 false
  br i1 %or.cond73, label %i29, label %common.ret

cont50:                                           ; preds = %i29
  %tail52 = tail call i64 @rt_tail(ptr %0, i64 %tail31)
  %guard53 = tail call i64 @rt_faulted(ptr %0)
  %trip54.not = icmp eq i64 %guard53, 0
  br i1 %trip54.not, label %cont55, label %common.ret

cont55:                                           ; preds = %cont50
  %head56 = tail call i64 @rt_head(ptr %0, i64 %tail47)
  %guard57 = tail call i64 @rt_faulted(ptr %0)
  %trip58.not = icmp eq i64 %guard57, 0
  br i1 %trip58.not, label %cont59, label %common.ret

cont59:                                           ; preds = %cont55
  %head60 = tail call i64 @rt_head(ptr %0, i64 %tail52)
  %guard61 = tail call i64 @rt_faulted(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont59
  %cmp64 = icmp eq i64 %head56, %head60
  %cmpw65 = zext i1 %cmp64 to i64
  br label %common.ret
}

define private fastcc i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i68, label %common.ret

i68:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i68, %cont, %"$apply1.8.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.8.exit" ], [ 0, %cont ], [ 0, %i68 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i68
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.8.exit"

i53.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %i59.i, label %"$apply1.8.exit"

i57.i:                                            ; preds = %cont.i
  %head5.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %i59.i, label %"$apply1.8.exit"

i59.i:                                            ; preds = %i57.i, %i53.i
  %rr.0.i = phi i64 [ %head5.i, %i57.i ], [ %head1.i, %i53.i ]
  br label %"$apply1.8.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i53.i, label %i57.i

"$apply1.8.exit":                                 ; preds = %cont4, %i53.i, %i57.i, %i59.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i59.i ], [ 0, %i57.i ], [ 0, %i53.i ], [ 0, %cont4 ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.8.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

define private fastcc i64 @move_right.16(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %trap, %cont1, %cont6, %cont10, %cont15, %cont19, %cont24, %cont28, %cont31, %cont35
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont39 ], [ 0, %cont35 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %cont6 ], [ 0, %cont1 ], [ 0, %trap ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 2)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

trap:                                             ; preds = %cont
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont1:                                            ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard4 = tail call i64 @rt_faulted(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont1
  %tail7 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont6
  %head12 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %head16 = tail call i64 @rt_head(ptr %0, i64 %tail7)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %tail21 = tail call i64 @rt_tail(ptr %0, i64 %tail7)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont19
  %head25 = tail call i64 @rt_head(ptr %0, i64 %tail21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head25, i64 0)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %cons32 = tail call i64 @rt_cons(ptr %0, i64 %head16, i64 %cons)
  %guard33 = tail call i64 @rt_faulted(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont31
  %cons36 = tail call i64 @rt_cons(ptr %0, i64 %head12, i64 %cons32)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %cont39, label %common.ret

cont39:                                           ; preds = %cont35
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 %res, i64 %cons36)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  %spec.select = select i1 %trip42.not, i64 %cons40, i64 0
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont68, %prologue, %cont, %cont4, %cont8, %cont12, %cont15, %cont19, %cont26, %cont30, %cont34, %cont37, %cont45, %cont49, %cont53, %cont57, %cont60
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont68 ], [ 0, %cont60 ], [ 0, %cont57 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont45 ], [ 0, %cont37 ], [ 0, %cont34 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %guard13 = tail call i64 @rt_enter(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont12
  %call = tail call fastcc i64 @move_right.16(ptr %0, i64 %cons9)
  tail call void @rt_leave(ptr %0)
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %call21 = tail call fastcc i64 @move_right.16(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 %call21, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont19
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %call, i64 %cons23)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont30
  %guard35 = tail call i64 @rt_enter(ptr %0)
  %trip36.not = icmp eq i64 %guard35, 0
  br i1 %trip36.not, label %cont37, label %common.ret

cont37:                                           ; preds = %cont34
  %call39 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %cons27, i64 %cons31)
  tail call void @rt_leave(ptr %0)
  %cons42 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard43 = tail call i64 @rt_faulted(ptr %0)
  %trip44.not = icmp eq i64 %guard43, 0
  br i1 %trip44.not, label %cont45, label %common.ret

cont45:                                           ; preds = %cont37
  %cons46 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons42)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont45
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %cons54 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons50)
  %guard55 = tail call i64 @rt_faulted(ptr %0)
  %trip56.not = icmp eq i64 %guard55, 0
  br i1 %trip56.not, label %cont57, label %common.ret

cont57:                                           ; preds = %cont53
  %guard58 = tail call i64 @rt_enter(ptr %0)
  %trip59.not = icmp eq i64 %guard58, 0
  br i1 %trip59.not, label %cont60, label %common.ret

cont60:                                           ; preds = %cont57
  %call63 = tail call fastcc i64 @"$eq0.0"(ptr %0, i64 %call, i64 %cons54)
  tail call void @rt_leave(ptr %0)
  %cons65 = tail call i64 @rt_cons(ptr %0, i64 %call63, i64 0)
  %guard66 = tail call i64 @rt_faulted(ptr %0)
  %trip67.not = icmp eq i64 %guard66, 0
  br i1 %trip67.not, label %cont68, label %common.ret

cont68:                                           ; preds = %cont60
  %cons69 = tail call i64 @rt_cons(ptr %0, i64 %call39, i64 %cons65)
  %guard70 = tail call i64 @rt_faulted(ptr %0)
  %trip71.not = icmp eq i64 %guard70, 0
  %spec.select = select i1 %trip71.not, i64 %cons69, i64 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc range(i64 0, 2) i64 @"$eq0.0"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i9:                                               ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

i19:                                              ; preds = %cont17
  %tail26 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

i29:                                              ; preds = %cont38
  %tail47 = tail call i64 @rt_tail(ptr %0, i64 %tail26)
  %guard48 = tail call i64 @rt_faulted(ptr %0)
  %trip49.not = icmp eq i64 %guard48, 0
  br i1 %trip49.not, label %cont50, label %common.ret

common.ret:                                       ; preds = %cont63, %prologue, %cont, %i9, %cont8, %cont13, %cont17, %i19, %cont29, %cont34, %cont38, %i29, %cont50, %cont55, %cont59
  %common.ret.op = phi i64 [ 0, %prologue ], [ 0, %cont59 ], [ 0, %cont55 ], [ 0, %cont50 ], [ 0, %i29 ], [ 0, %cont38 ], [ 0, %cont34 ], [ 0, %cont29 ], [ 0, %i19 ], [ 0, %cont17 ], [ 0, %cont13 ], [ 0, %cont8 ], [ 0, %i9 ], [ 0, %cont ], [ %cmpw65, %cont63 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %head1 = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  %cmp.not = icmp eq i64 %head, %head1
  %or.cond = select i1 %trip3.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i9, label %common.ret

cont8:                                            ; preds = %i9
  %tail10 = tail call i64 @rt_tail(ptr %0, i64 %2)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

cont13:                                           ; preds = %cont8
  %head14 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard15 = tail call i64 @rt_faulted(ptr %0)
  %trip16.not = icmp eq i64 %guard15, 0
  br i1 %trip16.not, label %cont17, label %common.ret

cont17:                                           ; preds = %cont13
  %head18 = tail call i64 @rt_head(ptr %0, i64 %tail10)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %cmp22.not = icmp eq i64 %head14, %head18
  %or.cond72 = select i1 %trip20.not, i1 %cmp22.not, i1 false
  br i1 %or.cond72, label %i19, label %common.ret

cont29:                                           ; preds = %i19
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %tail10)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %head35 = tail call i64 @rt_head(ptr %0, i64 %tail26)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %cont38, label %common.ret

cont38:                                           ; preds = %cont34
  %head39 = tail call i64 @rt_head(ptr %0, i64 %tail31)
  %guard40 = tail call i64 @rt_faulted(ptr %0)
  %trip41.not = icmp eq i64 %guard40, 0
  %cmp43.not = icmp eq i64 %head35, %head39
  %or.cond73 = select i1 %trip41.not, i1 %cmp43.not, i1 false
  br i1 %or.cond73, label %i29, label %common.ret

cont50:                                           ; preds = %i29
  %tail52 = tail call i64 @rt_tail(ptr %0, i64 %tail31)
  %guard53 = tail call i64 @rt_faulted(ptr %0)
  %trip54.not = icmp eq i64 %guard53, 0
  br i1 %trip54.not, label %cont55, label %common.ret

cont55:                                           ; preds = %cont50
  %head56 = tail call i64 @rt_head(ptr %0, i64 %tail47)
  %guard57 = tail call i64 @rt_faulted(ptr %0)
  %trip58.not = icmp eq i64 %guard57, 0
  br i1 %trip58.not, label %cont59, label %common.ret

cont59:                                           ; preds = %cont55
  %head60 = tail call i64 @rt_head(ptr %0, i64 %tail52)
  %guard61 = tail call i64 @rt_faulted(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont59
  %cmp64 = icmp eq i64 %head56, %head60
  %cmpw65 = zext i1 %cmp64 to i64
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i68, label %common.ret

i68:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i68, %cont, %"$apply1.8.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.8.exit" ], [ 0, %cont ], [ 0, %i68 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i68
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.8.exit"

i53.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %i59.i, label %"$apply1.8.exit"

i57.i:                                            ; preds = %cont.i
  %head5.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %i59.i, label %"$apply1.8.exit"

i59.i:                                            ; preds = %i57.i, %i53.i
  %rr.0.i = phi i64 [ %head5.i, %i57.i ], [ %head1.i, %i53.i ]
  br label %"$apply1.8.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i53.i, label %i57.i

"$apply1.8.exit":                                 ; preds = %cont4, %i53.i, %i57.i, %i59.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i59.i ], [ 0, %i57.i ], [ 0, %i53.i ], [ 0, %cont4 ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.8.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @move_right.16(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %trap, %cont1, %cont6, %cont10, %cont15, %cont19, %cont24, %cont28, %cont31, %cont35
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont39 ], [ 0, %cont35 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %cont6 ], [ 0, %cont1 ], [ 0, %trap ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 2)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

trap:                                             ; preds = %cont
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont1:                                            ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard4 = tail call i64 @rt_faulted(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont1
  %tail7 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont6
  %head12 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %head16 = tail call i64 @rt_head(ptr %0, i64 %tail7)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %tail21 = tail call i64 @rt_tail(ptr %0, i64 %tail7)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont19
  %head25 = tail call i64 @rt_head(ptr %0, i64 %tail21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head25, i64 0)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %cons32 = tail call i64 @rt_cons(ptr %0, i64 %head16, i64 %cons)
  %guard33 = tail call i64 @rt_faulted(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont31
  %cons36 = tail call i64 @rt_cons(ptr %0, i64 %head12, i64 %cons32)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %cont39, label %common.ret

cont39:                                           ; preds = %cont35
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 %res, i64 %cons36)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  %spec.select = select i1 %trip42.not, i64 %cons40, i64 0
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont68, %prologue, %cont, %cont4, %cont8, %cont12, %cont15, %cont19, %cont26, %cont30, %cont34, %cont37, %cont45, %cont49, %cont53, %cont57, %"$eq0.0.exit"
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont68 ], [ 0, %"$eq0.0.exit" ], [ 0, %cont57 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont45 ], [ 0, %cont37 ], [ 0, %cont34 ], [ 0, %cont30 ], [ 0, %cont26 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %guard13 = tail call i64 @rt_enter(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont12
  %call = tail call fastcc i64 @move_right.16(ptr %0, i64 %cons9)
  tail call void @rt_leave(ptr %0)
  %guard17 = tail call i64 @rt_enter(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %call21 = tail call fastcc i64 @move_right.16(ptr %0, i64 %call)
  tail call void @rt_leave(ptr %0)
  %cons23 = tail call i64 @rt_cons(ptr %0, i64 %call21, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %cont26, label %common.ret

cont26:                                           ; preds = %cont19
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %call, i64 %cons23)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

cont30:                                           ; preds = %cont26
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont30
  %guard35 = tail call i64 @rt_enter(ptr %0)
  %trip36.not = icmp eq i64 %guard35, 0
  br i1 %trip36.not, label %cont37, label %common.ret

cont37:                                           ; preds = %cont34
  %call39 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %cons27, i64 %cons31)
  tail call void @rt_leave(ptr %0)
  %cons42 = tail call i64 @rt_cons(ptr %0, i64 3, i64 0)
  %guard43 = tail call i64 @rt_faulted(ptr %0)
  %trip44.not = icmp eq i64 %guard43, 0
  br i1 %trip44.not, label %cont45, label %common.ret

cont45:                                           ; preds = %cont37
  %cons46 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons42)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont45
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 0, i64 %cons46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %cons54 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons50)
  %guard55 = tail call i64 @rt_faulted(ptr %0)
  %trip56.not = icmp eq i64 %guard55, 0
  br i1 %trip56.not, label %cont57, label %common.ret

cont57:                                           ; preds = %cont53
  %guard58 = tail call i64 @rt_enter(ptr %0)
  %trip59.not = icmp eq i64 %guard58, 0
  br i1 %trip59.not, label %cont60, label %common.ret

cont60:                                           ; preds = %cont57
  %head.i = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$eq0.0.exit"

i9.i:                                             ; preds = %cont.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %cont8.i, label %"$eq0.0.exit"

i19.i:                                            ; preds = %cont17.i
  %tail26.i = tail call i64 @rt_tail(ptr %0, i64 %tail.i)
  %guard27.i = tail call i64 @rt_faulted(ptr %0)
  %trip28.not.i = icmp eq i64 %guard27.i, 0
  br i1 %trip28.not.i, label %cont29.i, label %"$eq0.0.exit"

i29.i:                                            ; preds = %cont38.i
  %tail47.i = tail call i64 @rt_tail(ptr %0, i64 %tail26.i)
  %guard48.i = tail call i64 @rt_faulted(ptr %0)
  %trip49.not.i = icmp eq i64 %guard48.i, 0
  br i1 %trip49.not.i, label %cont50.i, label %"$eq0.0.exit"

cont.i:                                           ; preds = %cont60
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %cons54)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  %cmp.not.i = icmp eq i64 %head.i, %head1.i
  %or.cond.i = select i1 %trip3.not.i, i1 %cmp.not.i, i1 false
  br i1 %or.cond.i, label %i9.i, label %"$eq0.0.exit"

cont8.i:                                          ; preds = %i9.i
  %tail10.i = tail call i64 @rt_tail(ptr %0, i64 %cons54)
  %guard11.i = tail call i64 @rt_faulted(ptr %0)
  %trip12.not.i = icmp eq i64 %guard11.i, 0
  br i1 %trip12.not.i, label %cont13.i, label %"$eq0.0.exit"

cont13.i:                                         ; preds = %cont8.i
  %head14.i = tail call i64 @rt_head(ptr %0, i64 %tail.i)
  %guard15.i = tail call i64 @rt_faulted(ptr %0)
  %trip16.not.i = icmp eq i64 %guard15.i, 0
  br i1 %trip16.not.i, label %cont17.i, label %"$eq0.0.exit"

cont17.i:                                         ; preds = %cont13.i
  %head18.i = tail call i64 @rt_head(ptr %0, i64 %tail10.i)
  %guard19.i = tail call i64 @rt_faulted(ptr %0)
  %trip20.not.i = icmp eq i64 %guard19.i, 0
  %cmp22.not.i = icmp eq i64 %head14.i, %head18.i
  %or.cond72.i = select i1 %trip20.not.i, i1 %cmp22.not.i, i1 false
  br i1 %or.cond72.i, label %i19.i, label %"$eq0.0.exit"

cont29.i:                                         ; preds = %i19.i
  %tail31.i = tail call i64 @rt_tail(ptr %0, i64 %tail10.i)
  %guard32.i = tail call i64 @rt_faulted(ptr %0)
  %trip33.not.i = icmp eq i64 %guard32.i, 0
  br i1 %trip33.not.i, label %cont34.i, label %"$eq0.0.exit"

cont34.i:                                         ; preds = %cont29.i
  %head35.i = tail call i64 @rt_head(ptr %0, i64 %tail26.i)
  %guard36.i = tail call i64 @rt_faulted(ptr %0)
  %trip37.not.i = icmp eq i64 %guard36.i, 0
  br i1 %trip37.not.i, label %cont38.i, label %"$eq0.0.exit"

cont38.i:                                         ; preds = %cont34.i
  %head39.i = tail call i64 @rt_head(ptr %0, i64 %tail31.i)
  %guard40.i = tail call i64 @rt_faulted(ptr %0)
  %trip41.not.i = icmp eq i64 %guard40.i, 0
  %cmp43.not.i = icmp eq i64 %head35.i, %head39.i
  %or.cond73.i = select i1 %trip41.not.i, i1 %cmp43.not.i, i1 false
  br i1 %or.cond73.i, label %i29.i, label %"$eq0.0.exit"

cont50.i:                                         ; preds = %i29.i
  %tail52.i = tail call i64 @rt_tail(ptr %0, i64 %tail31.i)
  %guard53.i = tail call i64 @rt_faulted(ptr %0)
  %trip54.not.i = icmp eq i64 %guard53.i, 0
  br i1 %trip54.not.i, label %cont55.i, label %"$eq0.0.exit"

cont55.i:                                         ; preds = %cont50.i
  %head56.i = tail call i64 @rt_head(ptr %0, i64 %tail47.i)
  %guard57.i = tail call i64 @rt_faulted(ptr %0)
  %trip58.not.i = icmp eq i64 %guard57.i, 0
  br i1 %trip58.not.i, label %cont59.i, label %"$eq0.0.exit"

cont59.i:                                         ; preds = %cont55.i
  %head60.i = tail call i64 @rt_head(ptr %0, i64 %tail52.i)
  %guard61.i = tail call i64 @rt_faulted(ptr %0)
  %trip62.not.i = icmp eq i64 %guard61.i, 0
  br i1 %trip62.not.i, label %cont63.i, label %"$eq0.0.exit"

cont63.i:                                         ; preds = %cont59.i
  %cmp64.i = icmp eq i64 %head56.i, %head60.i
  %cmpw65.i = zext i1 %cmp64.i to i64
  br label %"$eq0.0.exit"

"$eq0.0.exit":                                    ; preds = %cont60, %i9.i, %i19.i, %i29.i, %cont.i, %cont8.i, %cont13.i, %cont17.i, %cont29.i, %cont34.i, %cont38.i, %cont50.i, %cont55.i, %cont59.i, %cont63.i
  %common.ret.op.i = phi i64 [ 0, %cont60 ], [ 0, %cont59.i ], [ 0, %cont55.i ], [ 0, %cont50.i ], [ 0, %i29.i ], [ 0, %cont38.i ], [ 0, %cont34.i ], [ 0, %cont29.i ], [ 0, %i19.i ], [ 0, %cont17.i ], [ 0, %cont13.i ], [ 0, %cont8.i ], [ 0, %i9.i ], [ 0, %cont.i ], [ %cmpw65.i, %cont63.i ]
  tail call void @rt_leave(ptr %0)
  %cons65 = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 0)
  %guard66 = tail call i64 @rt_faulted(ptr %0)
  %trip67.not = icmp eq i64 %guard66, 0
  br i1 %trip67.not, label %cont68, label %common.ret

cont68:                                           ; preds = %"$eq0.0.exit"
  %cons69 = tail call i64 @rt_cons(ptr %0, i64 %call39, i64 %cons65)
  %guard70 = tail call i64 @rt_faulted(ptr %0)
  %trip71.not = icmp eq i64 %guard70, 0
  %spec.select = select i1 %trip71.not, i64 %cons69, i64 0
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i68, label %common.ret

i68:                                              ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %i68, %cont, %"$apply1.8.exit", %cont10, %cont14
  %common.ret.op = phi i64 [ %spec.select, %cont14 ], [ 0, %cont10 ], [ 0, %"$apply1.8.exit" ], [ 0, %cont ], [ 0, %i68 ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i68
  %guard2 = tail call i64 @rt_enter(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %head.i = tail call i64 @rt_head(ptr %0, i64 %2)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$apply1.8.exit"

i53.i:                                            ; preds = %cont.i
  %head1.i = tail call i64 @rt_head(ptr %0, i64 %head)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %i59.i, label %"$apply1.8.exit"

i57.i:                                            ; preds = %cont.i
  %head5.i = tail call i64 @rt_head(ptr %0, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %i59.i, label %"$apply1.8.exit"

i59.i:                                            ; preds = %i57.i, %i53.i
  %rr.0.i = phi i64 [ %head5.i, %i57.i ], [ %head1.i, %i53.i ]
  br label %"$apply1.8.exit"

cont.i:                                           ; preds = %cont4
  %cmp.not.i = icmp eq i64 %head.i, 0
  br i1 %cmp.not.i, label %i53.i, label %i57.i

"$apply1.8.exit":                                 ; preds = %cont4, %i53.i, %i57.i, %i59.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i59.i ], [ 0, %i57.i ], [ 0, %i53.i ], [ 0, %cont4 ]
  tail call void @rt_leave(ptr %0)
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %"$apply1.8.exit"
  %guard12 = tail call i64 @rt_enter(ptr %0)
  %trip13.not = icmp eq i64 %guard12, 0
  br i1 %trip13.not, label %cont14, label %common.ret

cont14:                                           ; preds = %cont10
  %call17 = tail call fastcc i64 @"$list_map.12"(ptr %0, i64 %tail, i64 %2)
  tail call void @rt_leave(ptr %0)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %common.ret.op.i, i64 %call17)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  %spec.select = select i1 %trip20.not, i64 %cons, i64 0
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @move_right.16(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %cont39, %prologue, %trap, %cont1, %cont6, %cont10, %cont15, %cont19, %cont24, %cont28, %cont31, %cont35
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont39 ], [ 0, %cont35 ], [ 0, %cont31 ], [ 0, %cont28 ], [ 0, %cont24 ], [ 0, %cont19 ], [ 0, %cont15 ], [ 0, %cont10 ], [ 0, %cont6 ], [ 0, %cont1 ], [ 0, %trap ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %head, i64 2)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

trap:                                             ; preds = %cont
  %trap2 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont1:                                            ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard4 = tail call i64 @rt_faulted(ptr %0)
  %trip5.not = icmp eq i64 %guard4, 0
  br i1 %trip5.not, label %cont6, label %common.ret

cont6:                                            ; preds = %cont1
  %tail7 = tail call i64 @rt_tail(ptr %0, i64 %tail)
  %guard8 = tail call i64 @rt_faulted(ptr %0)
  %trip9.not = icmp eq i64 %guard8, 0
  br i1 %trip9.not, label %cont10, label %common.ret

cont10:                                           ; preds = %cont6
  %head12 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

cont15:                                           ; preds = %cont10
  %head16 = tail call i64 @rt_head(ptr %0, i64 %tail7)
  %guard17 = tail call i64 @rt_faulted(ptr %0)
  %trip18.not = icmp eq i64 %guard17, 0
  br i1 %trip18.not, label %cont19, label %common.ret

cont19:                                           ; preds = %cont15
  %tail21 = tail call i64 @rt_tail(ptr %0, i64 %tail7)
  %guard22 = tail call i64 @rt_faulted(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont19
  %head25 = tail call i64 @rt_head(ptr %0, i64 %tail21)
  %guard26 = tail call i64 @rt_faulted(ptr %0)
  %trip27.not = icmp eq i64 %guard26, 0
  br i1 %trip27.not, label %cont28, label %common.ret

cont28:                                           ; preds = %cont24
  %cons = tail call i64 @rt_cons(ptr %0, i64 %head25, i64 0)
  %guard29 = tail call i64 @rt_faulted(ptr %0)
  %trip30.not = icmp eq i64 %guard29, 0
  br i1 %trip30.not, label %cont31, label %common.ret

cont31:                                           ; preds = %cont28
  %cons32 = tail call i64 @rt_cons(ptr %0, i64 %head16, i64 %cons)
  %guard33 = tail call i64 @rt_faulted(ptr %0)
  %trip34.not = icmp eq i64 %guard33, 0
  br i1 %trip34.not, label %cont35, label %common.ret

cont35:                                           ; preds = %cont31
  %cons36 = tail call i64 @rt_cons(ptr %0, i64 %head12, i64 %cons32)
  %guard37 = tail call i64 @rt_faulted(ptr %0)
  %trip38.not = icmp eq i64 %guard37, 0
  br i1 %trip38.not, label %cont39, label %common.ret

cont39:                                           ; preds = %cont35
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 %res, i64 %cons36)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  %spec.select = select i1 %trip42.not, i64 %cons40, i64 0
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
