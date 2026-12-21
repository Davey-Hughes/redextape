;; example-first-big
;; source:
;;   fn big(x) {
;;       x > 10
;;   }
;;
;;   let first = match [12, 4] {
;;       [] => Option::None,
;;       [x] => if big(x) {
;;           Option::Some(x)
;;       } else {
;;           Option::None
;;       }
;;       all => all.find(big),
;;   };
;;
;;   first.and_then(|x| Option::Some(x + 3)).unwrap_or(0)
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
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i132:                                             ; preds = %cont4
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %i171, label %common.ret

i136:                                             ; preds = %cont4
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i141, label %i162

i141:                                             ; preds = %i136
  %tail = tail call i64 @rt_tail(ptr %0, i64 %cons1)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i145:                                             ; preds = %cont15
  %head = tail call i64 @rt_head(ptr %0, i64 %cons1)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

i152:                                             ; preds = %cont24
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

i158:                                             ; preds = %cont24
  %cons35 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %i171, label %common.ret

i162:                                             ; preds = %i136, %cont15
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i171:                                             ; preds = %i158, %cont30, %i132, %cont46
  %r0.0 = phi i64 [ %call48, %cont46 ], [ %cons35, %i158 ], [ %cons31, %cont30 ], [ %cons5, %i132 ]
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %i132, %i141, %i145, %cont21, %i152, %cont30, %i158, %i162, %cont43, %i171, %cont53, %cont56, %cont63
  %common.ret.op = phi i64 [ %call66, %cont63 ], [ 0, %cont56 ], [ 0, %cont53 ], [ 0, %i171 ], [ 0, %cont43 ], [ 0, %i162 ], [ 0, %i158 ], [ 0, %cont30 ], [ 0, %i152 ], [ 0, %cont21 ], [ 0, %i145 ], [ 0, %i141 ], [ 0, %i132 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 12, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i136, label %i132

cont15:                                           ; preds = %i141
  %isempty16 = tail call i64 @rt_is_empty(ptr %0, i64 %tail)
  %1 = icmp eq i64 %isempty16, 0
  br i1 %1, label %i162, label %i145

cont21:                                           ; preds = %i145
  %guard22 = tail call i64 @rt_enter(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont21
  %cmp.i = icmp slt i64 %head, 11
  tail call void @rt_leave(ptr %0)
  br i1 %cmp.i, label %i158, label %i152

cont30:                                           ; preds = %i152
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons27)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %i171, label %common.ret

cont43:                                           ; preds = %i162
  %guard44 = tail call i64 @rt_enter(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %cont46, label %common.ret

cont46:                                           ; preds = %cont43
  %call48 = tail call fastcc i64 @"$list_find.12"(ptr %0, i64 %cons1, i64 %cons40)
  tail call void @rt_leave(ptr %0)
  br label %i171

cont53:                                           ; preds = %i171
  %guard54 = tail call i64 @rt_enter(ptr %0)
  %trip55.not = icmp eq i64 %guard54, 0
  br i1 %trip55.not, label %cont56, label %common.ret

cont56:                                           ; preds = %cont53
  %call59 = tail call fastcc i64 @"$option_and_then.26"(ptr %0, i64 %r0.0, i64 %cons50)
  tail call void @rt_leave(ptr %0)
  %guard61 = tail call i64 @rt_enter(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont56
  %call66 = tail call fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %call59)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i30:                                              ; preds = %cont
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

i34:                                              ; preds = %cont
  %head6 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7 = tail call i64 @rt_faulted(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

i39:                                              ; preds = %cont9
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %2, i64 3)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i48:                                              ; preds = %cont9
  %head23 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i50, label %common.ret

common.ret:                                       ; preds = %prologue, %i30, %i34, %trap, %cont14, %cont18, %i48, %i50
  %common.ret.op = phi i64 [ %rr.0, %i50 ], [ 0, %i48 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %i34 ], [ 0, %i30 ], [ 0, %prologue ]
  ret i64 %common.ret.op

i50:                                              ; preds = %i48, %cont18, %cont3
  %rr.0 = phi i64 [ %head23, %i48 ], [ %cons19, %cont18 ], [ %cmpw.i, %cont3 ]
  br label %common.ret

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i30, label %i34

cont3:                                            ; preds = %i30
  %cmp.i = icmp sgt i64 %2, 10
  %cmpw.i = zext i1 %cmp.i to i64
  tail call void @rt_leave(ptr %0)
  br label %i50

cont9:                                            ; preds = %i34
  %cmp10.not = icmp eq i64 %head6, 1
  br i1 %cmp10.not, label %i39, label %i48

trap:                                             ; preds = %i39
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %i39
  %res = extractvalue { i64, i1 } %addo, 0
  %cons = tail call i64 @rt_cons(ptr %0, i64 %res, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %i50, label %common.ret
}

define private fastcc i64 @"$list_find.12"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  br label %i55

i55:                                              ; preds = %cont13, %prologue
  %r2.0 = phi i64 [ %1, %prologue ], [ %tail, %cont13 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i62, label %i81

i62:                                              ; preds = %i55
  %head = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i72:                                              ; preds = %cont5
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r2.0)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

i81:                                              ; preds = %cont5, %i55
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

common.ret:                                       ; preds = %i62, %cont, %i72, %cont13, %i81, %"$list_first.0.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$list_first.0.exit" ], [ 0, %i81 ], [ 0, %cont13 ], [ 0, %i72 ], [ 0, %cont ], [ 0, %i62 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i62
  %guard3 = tail call i64 @rt_enter(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head)
  tail call void @rt_leave(ptr %0)
  %jz8 = icmp eq i64 %call, 0
  br i1 %jz8, label %i72, label %i81

cont13:                                           ; preds = %i72
  %guard14 = tail call i64 @rt_tick(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %i55, label %common.ret

cont20:                                           ; preds = %i81
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.i, label %i9.i, label %i5.i

i5.i:                                             ; preds = %cont20
  %cons.i = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %i15.i, label %"$list_first.0.exit"

i9.i:                                             ; preds = %cont20
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$list_first.0.exit"

i15.i:                                            ; preds = %cont8.i, %i5.i
  %rr.0.i = phi i64 [ %cons9.i, %cont8.i ], [ %cons.i, %i5.i ]
  br label %"$list_first.0.exit"

cont4.i:                                          ; preds = %i9.i
  %cons5.i = tail call i64 @rt_cons(ptr %0, i64 %head.i, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %cont8.i, label %"$list_first.0.exit"

cont8.i:                                          ; preds = %cont4.i
  %cons9.i = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons5.i)
  %guard10.i = tail call i64 @rt_faulted(ptr %0)
  %trip11.not.i = icmp eq i64 %guard10.i, 0
  br i1 %trip11.not.i, label %i15.i, label %"$list_first.0.exit"

"$list_first.0.exit":                             ; preds = %i5.i, %i9.i, %i15.i, %cont4.i, %cont8.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i15.i ], [ 0, %cont8.i ], [ 0, %cont4.i ], [ 0, %i9.i ], [ 0, %i5.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  %cmp.not = icmp eq i64 %head, 1
  %or.cond = select i1 %trip.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i95, label %common.ret

i95:                                              ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

common.ret:                                       ; preds = %cont4, %prologue, %i95
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont4 ], [ 0, %i95 ]
  ret i64 %common.ret.op

cont4:                                            ; preds = %i95
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  %spec.select = select i1 %trip7.not, i64 %head5, i64 0
  br label %common.ret
}

define private fastcc i64 @"$option_and_then.26"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i111:                                             ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i120:                                             ; preds = %cont
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  %spec.select = select i1 %trip15.not, i64 %cons, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i120, %cont11, %prologue, %i111, %cont4, %cont8
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i120 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %i111 ], [ %call, %cont11 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 1
  br i1 %cmp.not, label %i111, label %i120

cont4:                                            ; preds = %i111
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head5)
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

declare i64 @rt_is_empty(ptr, i64) local_unnamed_addr

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i132:                                             ; preds = %cont4
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %i171, label %common.ret

i136:                                             ; preds = %cont4
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i141, label %i162

i141:                                             ; preds = %i136
  %tail = tail call i64 @rt_tail(ptr %0, i64 %cons1)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i145:                                             ; preds = %cont15
  %head = tail call i64 @rt_head(ptr %0, i64 %cons1)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

i152:                                             ; preds = %cont24
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

i158:                                             ; preds = %cont24
  %cons35 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %i171, label %common.ret

i162:                                             ; preds = %i136, %cont15
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i171:                                             ; preds = %i158, %cont30, %i132, %cont46
  %r0.0 = phi i64 [ %call48, %cont46 ], [ %cons35, %i158 ], [ %cons31, %cont30 ], [ %cons5, %i132 ]
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %i132, %i141, %i145, %cont21, %i152, %cont30, %i158, %i162, %cont43, %i171, %cont53, %cont56, %cont63
  %common.ret.op = phi i64 [ %call66, %cont63 ], [ 0, %cont56 ], [ 0, %cont53 ], [ 0, %i171 ], [ 0, %cont43 ], [ 0, %i162 ], [ 0, %i158 ], [ 0, %cont30 ], [ 0, %i152 ], [ 0, %cont21 ], [ 0, %i145 ], [ 0, %i141 ], [ 0, %i132 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 12, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i136, label %i132

cont15:                                           ; preds = %i141
  %isempty16 = tail call i64 @rt_is_empty(ptr %0, i64 %tail)
  %1 = icmp eq i64 %isempty16, 0
  br i1 %1, label %i162, label %i145

cont21:                                           ; preds = %i145
  %guard22 = tail call i64 @rt_enter(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont21
  %cmp.i = icmp slt i64 %head, 11
  tail call void @rt_leave(ptr %0)
  br i1 %cmp.i, label %i158, label %i152

cont30:                                           ; preds = %i152
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons27)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %i171, label %common.ret

cont43:                                           ; preds = %i162
  %guard44 = tail call i64 @rt_enter(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %cont46, label %common.ret

cont46:                                           ; preds = %cont43
  %call48 = tail call fastcc i64 @"$list_find.12"(ptr %0, i64 %cons1, i64 %cons40)
  tail call void @rt_leave(ptr %0)
  br label %i171

cont53:                                           ; preds = %i171
  %guard54 = tail call i64 @rt_enter(ptr %0)
  %trip55.not = icmp eq i64 %guard54, 0
  br i1 %trip55.not, label %cont56, label %common.ret

cont56:                                           ; preds = %cont53
  %call59 = tail call fastcc i64 @"$option_and_then.26"(ptr %0, i64 %r0.0, i64 %cons50)
  tail call void @rt_leave(ptr %0)
  %guard61 = tail call i64 @rt_enter(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont56
  %call66 = tail call fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %call59)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i30:                                              ; preds = %cont
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

i34:                                              ; preds = %cont
  %head6 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7 = tail call i64 @rt_faulted(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

i39:                                              ; preds = %cont9
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %2, i64 3)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i48:                                              ; preds = %cont9
  %head23 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i50, label %common.ret

common.ret:                                       ; preds = %prologue, %i30, %i34, %trap, %cont14, %cont18, %i48, %i50
  %common.ret.op = phi i64 [ %rr.0, %i50 ], [ 0, %i48 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %i34 ], [ 0, %i30 ], [ 0, %prologue ]
  ret i64 %common.ret.op

i50:                                              ; preds = %i48, %cont18, %cont3
  %rr.0 = phi i64 [ %head23, %i48 ], [ %cons19, %cont18 ], [ %cmpw.i, %cont3 ]
  br label %common.ret

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i30, label %i34

cont3:                                            ; preds = %i30
  %cmp.i = icmp sgt i64 %2, 10
  %cmpw.i = zext i1 %cmp.i to i64
  tail call void @rt_leave(ptr %0)
  br label %i50

cont9:                                            ; preds = %i34
  %cmp10.not = icmp eq i64 %head6, 1
  br i1 %cmp10.not, label %i39, label %i48

trap:                                             ; preds = %i39
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %i39
  %res = extractvalue { i64, i1 } %addo, 0
  %cons = tail call i64 @rt_cons(ptr %0, i64 %res, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %i50, label %common.ret
}

define private fastcc i64 @"$list_find.12"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  br label %i55

i55:                                              ; preds = %cont13, %prologue
  %r2.0 = phi i64 [ %1, %prologue ], [ %tail, %cont13 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i62, label %i81

i62:                                              ; preds = %i55
  %head = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i72:                                              ; preds = %cont5
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r2.0)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

i81:                                              ; preds = %cont5, %i55
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

common.ret:                                       ; preds = %i62, %cont, %i72, %cont13, %i81, %"$list_first.0.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$list_first.0.exit" ], [ 0, %i81 ], [ 0, %cont13 ], [ 0, %i72 ], [ 0, %cont ], [ 0, %i62 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i62
  %guard3 = tail call i64 @rt_enter(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head)
  tail call void @rt_leave(ptr %0)
  %jz8 = icmp eq i64 %call, 0
  br i1 %jz8, label %i72, label %i81

cont13:                                           ; preds = %i72
  %guard14 = tail call i64 @rt_tick(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %i55, label %common.ret

cont20:                                           ; preds = %i81
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.i, label %i9.i, label %i5.i

i5.i:                                             ; preds = %cont20
  %cons.i = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %i15.i, label %"$list_first.0.exit"

i9.i:                                             ; preds = %cont20
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$list_first.0.exit"

i15.i:                                            ; preds = %cont8.i, %i5.i
  %rr.0.i = phi i64 [ %cons9.i, %cont8.i ], [ %cons.i, %i5.i ]
  br label %"$list_first.0.exit"

cont4.i:                                          ; preds = %i9.i
  %cons5.i = tail call i64 @rt_cons(ptr %0, i64 %head.i, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %cont8.i, label %"$list_first.0.exit"

cont8.i:                                          ; preds = %cont4.i
  %cons9.i = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons5.i)
  %guard10.i = tail call i64 @rt_faulted(ptr %0)
  %trip11.not.i = icmp eq i64 %guard10.i, 0
  br i1 %trip11.not.i, label %i15.i, label %"$list_first.0.exit"

"$list_first.0.exit":                             ; preds = %i5.i, %i9.i, %i15.i, %cont4.i, %cont8.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i15.i ], [ 0, %cont8.i ], [ 0, %cont4.i ], [ 0, %i9.i ], [ 0, %i5.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  %cmp.not = icmp eq i64 %head, 1
  %or.cond = select i1 %trip.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i95, label %common.ret

i95:                                              ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

common.ret:                                       ; preds = %cont4, %prologue, %i95
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont4 ], [ 0, %i95 ]
  ret i64 %common.ret.op

cont4:                                            ; preds = %i95
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  %spec.select = select i1 %trip7.not, i64 %head5, i64 0
  br label %common.ret
}

define private fastcc i64 @"$option_and_then.26"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i111:                                             ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i120:                                             ; preds = %cont
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  %spec.select = select i1 %trip15.not, i64 %cons, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i120, %cont11, %prologue, %i111, %cont4, %cont8
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i120 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %i111 ], [ %call, %cont11 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 1
  br i1 %cmp.not, label %i111, label %i120

cont4:                                            ; preds = %i111
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head5)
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

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i132:                                             ; preds = %cont4
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %i171, label %common.ret

i136:                                             ; preds = %cont4
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i141, label %i162

i141:                                             ; preds = %i136
  %tail = tail call i64 @rt_tail(ptr %0, i64 %cons1)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i145:                                             ; preds = %cont15
  %head = tail call i64 @rt_head(ptr %0, i64 %cons1)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

i152:                                             ; preds = %cont24
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

i158:                                             ; preds = %cont24
  %cons35 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %i171, label %common.ret

i162:                                             ; preds = %i136, %cont15
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i171:                                             ; preds = %i158, %cont30, %i132, %cont46
  %r0.0 = phi i64 [ %call48, %cont46 ], [ %cons35, %i158 ], [ %cons31, %cont30 ], [ %cons5, %i132 ]
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %i132, %i141, %i145, %cont21, %i152, %cont30, %i158, %i162, %cont43, %i171, %cont53, %cont56, %cont63
  %common.ret.op = phi i64 [ %call66, %cont63 ], [ 0, %cont56 ], [ 0, %cont53 ], [ 0, %i171 ], [ 0, %cont43 ], [ 0, %i162 ], [ 0, %i158 ], [ 0, %cont30 ], [ 0, %i152 ], [ 0, %cont21 ], [ 0, %i145 ], [ 0, %i141 ], [ 0, %i132 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 12, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i136, label %i132

cont15:                                           ; preds = %i141
  %isempty16 = tail call i64 @rt_is_empty(ptr %0, i64 %tail)
  %1 = icmp eq i64 %isempty16, 0
  br i1 %1, label %i162, label %i145

cont21:                                           ; preds = %i145
  %guard22 = tail call i64 @rt_enter(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont21
  %cmp.i = icmp slt i64 %head, 11
  tail call void @rt_leave(ptr %0)
  br i1 %cmp.i, label %i158, label %i152

cont30:                                           ; preds = %i152
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons27)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %i171, label %common.ret

cont43:                                           ; preds = %i162
  %guard44 = tail call i64 @rt_enter(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %cont46, label %common.ret

cont46:                                           ; preds = %cont43
  %call48 = tail call fastcc i64 @"$list_find.12"(ptr %0, i64 %cons1, i64 %cons40)
  tail call void @rt_leave(ptr %0)
  br label %i171

cont53:                                           ; preds = %i171
  %guard54 = tail call i64 @rt_enter(ptr %0)
  %trip55.not = icmp eq i64 %guard54, 0
  br i1 %trip55.not, label %cont56, label %common.ret

cont56:                                           ; preds = %cont53
  %call59 = tail call fastcc i64 @"$option_and_then.26"(ptr %0, i64 %r0.0, i64 %cons50)
  tail call void @rt_leave(ptr %0)
  %guard61 = tail call i64 @rt_enter(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont56
  %call66 = tail call fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %call59)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i30:                                              ; preds = %cont
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

i34:                                              ; preds = %cont
  %head6 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7 = tail call i64 @rt_faulted(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

i39:                                              ; preds = %cont9
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %2, i64 3)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i48:                                              ; preds = %cont9
  %head23 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i50, label %common.ret

common.ret:                                       ; preds = %prologue, %i30, %i34, %trap, %cont14, %cont18, %i48, %i50
  %common.ret.op = phi i64 [ %rr.0, %i50 ], [ 0, %i48 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %i34 ], [ 0, %i30 ], [ 0, %prologue ]
  ret i64 %common.ret.op

i50:                                              ; preds = %i48, %cont18, %cont3
  %rr.0 = phi i64 [ %head23, %i48 ], [ %cons19, %cont18 ], [ %cmpw.i, %cont3 ]
  br label %common.ret

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i30, label %i34

cont3:                                            ; preds = %i30
  %cmp.i = icmp sgt i64 %2, 10
  %cmpw.i = zext i1 %cmp.i to i64
  tail call void @rt_leave(ptr %0)
  br label %i50

cont9:                                            ; preds = %i34
  %cmp10.not = icmp eq i64 %head6, 1
  br i1 %cmp10.not, label %i39, label %i48

trap:                                             ; preds = %i39
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %i39
  %res = extractvalue { i64, i1 } %addo, 0
  %cons = tail call i64 @rt_cons(ptr %0, i64 %res, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %i50, label %common.ret
}

define private fastcc i64 @"$list_find.12"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  br label %i55

i55:                                              ; preds = %cont13, %prologue
  %r2.0 = phi i64 [ %1, %prologue ], [ %tail, %cont13 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i62, label %i81

i62:                                              ; preds = %i55
  %head = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i72:                                              ; preds = %cont5
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r2.0)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

i81:                                              ; preds = %cont5, %i55
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

common.ret:                                       ; preds = %i62, %cont, %i72, %cont13, %i81, %"$list_first.0.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$list_first.0.exit" ], [ 0, %i81 ], [ 0, %cont13 ], [ 0, %i72 ], [ 0, %cont ], [ 0, %i62 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i62
  %guard3 = tail call i64 @rt_enter(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head)
  tail call void @rt_leave(ptr %0)
  %jz8 = icmp eq i64 %call, 0
  br i1 %jz8, label %i72, label %i81

cont13:                                           ; preds = %i72
  %guard14 = tail call i64 @rt_tick(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %i55, label %common.ret

cont20:                                           ; preds = %i81
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.i, label %i9.i, label %i5.i

i5.i:                                             ; preds = %cont20
  %cons.i = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %i15.i, label %"$list_first.0.exit"

i9.i:                                             ; preds = %cont20
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$list_first.0.exit"

i15.i:                                            ; preds = %cont8.i, %i5.i
  %rr.0.i = phi i64 [ %cons9.i, %cont8.i ], [ %cons.i, %i5.i ]
  br label %"$list_first.0.exit"

cont4.i:                                          ; preds = %i9.i
  %cons5.i = tail call i64 @rt_cons(ptr %0, i64 %head.i, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %cont8.i, label %"$list_first.0.exit"

cont8.i:                                          ; preds = %cont4.i
  %cons9.i = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons5.i)
  %guard10.i = tail call i64 @rt_faulted(ptr %0)
  %trip11.not.i = icmp eq i64 %guard10.i, 0
  br i1 %trip11.not.i, label %i15.i, label %"$list_first.0.exit"

"$list_first.0.exit":                             ; preds = %i5.i, %i9.i, %i15.i, %cont4.i, %cont8.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i15.i ], [ 0, %cont8.i ], [ 0, %cont4.i ], [ 0, %i9.i ], [ 0, %i5.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %1) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  %cmp.not = icmp eq i64 %head, 1
  %or.cond = select i1 %trip.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i95, label %common.ret

i95:                                              ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

common.ret:                                       ; preds = %cont4, %prologue, %i95
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont4 ], [ 0, %i95 ]
  ret i64 %common.ret.op

cont4:                                            ; preds = %i95
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  %spec.select = select i1 %trip7.not, i64 %head5, i64 0
  br label %common.ret
}

define private fastcc i64 @"$option_and_then.26"(ptr %0, i64 %1, i64 %2) unnamed_addr {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i111:                                             ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i120:                                             ; preds = %cont
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  %spec.select = select i1 %trip15.not, i64 %cons, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i120, %cont11, %prologue, %i111, %cont4, %cont8
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i120 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %i111 ], [ %call, %cont11 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 1
  br i1 %cmp.not, label %i111, label %i120

cont4:                                            ; preds = %i111
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head5)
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

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i132:                                             ; preds = %cont4
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %i171, label %common.ret

i136:                                             ; preds = %cont4
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i141, label %i162

i141:                                             ; preds = %i136
  %tail = tail call i64 @rt_tail(ptr %0, i64 %cons1)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i145:                                             ; preds = %cont15
  %head = tail call i64 @rt_head(ptr %0, i64 %cons1)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

i152:                                             ; preds = %cont24
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

i158:                                             ; preds = %cont24
  %cons35 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %i171, label %common.ret

i162:                                             ; preds = %i136, %cont15
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i171:                                             ; preds = %i158, %cont30, %i132, %cont46
  %r0.0 = phi i64 [ %call48, %cont46 ], [ %cons35, %i158 ], [ %cons31, %cont30 ], [ %cons5, %i132 ]
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %i132, %i141, %i145, %cont21, %i152, %cont30, %i158, %i162, %cont43, %i171, %cont53, %cont56, %cont63
  %common.ret.op = phi i64 [ %call66, %cont63 ], [ 0, %cont56 ], [ 0, %cont53 ], [ 0, %i171 ], [ 0, %cont43 ], [ 0, %i162 ], [ 0, %i158 ], [ 0, %cont30 ], [ 0, %i152 ], [ 0, %cont21 ], [ 0, %i145 ], [ 0, %i141 ], [ 0, %i132 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 12, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i136, label %i132

cont15:                                           ; preds = %i141
  %isempty16 = tail call i64 @rt_is_empty(ptr %0, i64 %tail)
  %1 = icmp eq i64 %isempty16, 0
  br i1 %1, label %i162, label %i145

cont21:                                           ; preds = %i145
  %guard22 = tail call i64 @rt_enter(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont21
  %cmp.i = icmp slt i64 %head, 11
  tail call void @rt_leave(ptr %0)
  br i1 %cmp.i, label %i158, label %i152

cont30:                                           ; preds = %i152
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons27)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %i171, label %common.ret

cont43:                                           ; preds = %i162
  %guard44 = tail call i64 @rt_enter(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %cont46, label %common.ret

cont46:                                           ; preds = %cont43
  %call48 = tail call fastcc i64 @"$list_find.12"(ptr %0, i64 %cons1, i64 %cons40)
  tail call void @rt_leave(ptr %0)
  br label %i171

cont53:                                           ; preds = %i171
  %guard54 = tail call i64 @rt_enter(ptr %0)
  %trip55.not = icmp eq i64 %guard54, 0
  br i1 %trip55.not, label %cont56, label %common.ret

cont56:                                           ; preds = %cont53
  %call59 = tail call fastcc i64 @"$option_and_then.26"(ptr %0, i64 %r0.0, i64 %cons50)
  tail call void @rt_leave(ptr %0)
  %guard61 = tail call i64 @rt_enter(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %cont56
  %call66 = tail call fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %call59)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i30:                                              ; preds = %cont
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

i34:                                              ; preds = %cont
  %head6 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7 = tail call i64 @rt_faulted(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

i39:                                              ; preds = %cont9
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %2, i64 3)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i48:                                              ; preds = %cont9
  %head23 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i50, label %common.ret

common.ret:                                       ; preds = %prologue, %i30, %i34, %trap, %cont14, %cont18, %i48, %i50
  %common.ret.op = phi i64 [ %rr.0, %i50 ], [ 0, %i48 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %i34 ], [ 0, %i30 ], [ 0, %prologue ]
  ret i64 %common.ret.op

i50:                                              ; preds = %i48, %cont18, %cont3
  %rr.0 = phi i64 [ %head23, %i48 ], [ %cons19, %cont18 ], [ %cmpw.i, %cont3 ]
  br label %common.ret

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i30, label %i34

cont3:                                            ; preds = %i30
  %cmp.i = icmp sgt i64 %2, 10
  %cmpw.i = zext i1 %cmp.i to i64
  tail call void @rt_leave(ptr %0)
  br label %i50

cont9:                                            ; preds = %i34
  %cmp10.not = icmp eq i64 %head6, 1
  br i1 %cmp10.not, label %i39, label %i48

trap:                                             ; preds = %i39
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %i39
  %res = extractvalue { i64, i1 } %addo, 0
  %cons = tail call i64 @rt_cons(ptr %0, i64 %res, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %i50, label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$list_find.12"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  br label %i55

i55:                                              ; preds = %cont13, %prologue
  %r2.0 = phi i64 [ %1, %prologue ], [ %tail, %cont13 ]
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.not = icmp eq i64 %isempty, 0
  br i1 %jz.not, label %i62, label %i81

i62:                                              ; preds = %i55
  %head = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i72:                                              ; preds = %cont5
  %tail = tail call i64 @rt_tail(ptr %0, i64 %r2.0)
  %guard11 = tail call i64 @rt_faulted(ptr %0)
  %trip12.not = icmp eq i64 %guard11, 0
  br i1 %trip12.not, label %cont13, label %common.ret

i81:                                              ; preds = %cont5, %i55
  %guard18 = tail call i64 @rt_enter(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

common.ret:                                       ; preds = %i62, %cont, %i72, %cont13, %i81, %"$list_first.0.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i, %"$list_first.0.exit" ], [ 0, %i81 ], [ 0, %cont13 ], [ 0, %i72 ], [ 0, %cont ], [ 0, %i62 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %i62
  %guard3 = tail call i64 @rt_enter(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head)
  tail call void @rt_leave(ptr %0)
  %jz8 = icmp eq i64 %call, 0
  br i1 %jz8, label %i72, label %i81

cont13:                                           ; preds = %i72
  %guard14 = tail call i64 @rt_tick(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %i55, label %common.ret

cont20:                                           ; preds = %i81
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0)
  %jz.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.i, label %i9.i, label %i5.i

i5.i:                                             ; preds = %cont20
  %cons.i = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %i15.i, label %"$list_first.0.exit"

i9.i:                                             ; preds = %cont20
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r2.0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$list_first.0.exit"

i15.i:                                            ; preds = %cont8.i, %i5.i
  %rr.0.i = phi i64 [ %cons9.i, %cont8.i ], [ %cons.i, %i5.i ]
  br label %"$list_first.0.exit"

cont4.i:                                          ; preds = %i9.i
  %cons5.i = tail call i64 @rt_cons(ptr %0, i64 %head.i, i64 0)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %cont8.i, label %"$list_first.0.exit"

cont8.i:                                          ; preds = %cont4.i
  %cons9.i = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons5.i)
  %guard10.i = tail call i64 @rt_faulted(ptr %0)
  %trip11.not.i = icmp eq i64 %guard10.i, 0
  br i1 %trip11.not.i, label %i15.i, label %"$list_first.0.exit"

"$list_first.0.exit":                             ; preds = %i5.i, %i9.i, %i15.i, %cont4.i, %cont8.i
  %common.ret.op.i = phi i64 [ %rr.0.i, %i15.i ], [ 0, %cont8.i ], [ 0, %cont4.i ], [ 0, %i9.i ], [ 0, %i5.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$option_unwrap_or.22"(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  %cmp.not = icmp eq i64 %head, 1
  %or.cond = select i1 %trip.not, i1 %cmp.not, i1 false
  br i1 %or.cond, label %i95, label %common.ret

i95:                                              ; preds = %prologue
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

common.ret:                                       ; preds = %cont4, %prologue, %i95
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %cont4 ], [ 0, %i95 ]
  ret i64 %common.ret.op

cont4:                                            ; preds = %i95
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  %spec.select = select i1 %trip7.not, i64 %head5, i64 0
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @"$option_and_then.26"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i111:                                             ; preds = %cont
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

i120:                                             ; preds = %cont
  %cons = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  %spec.select = select i1 %trip15.not, i64 %cons, i64 0
  br label %common.ret

common.ret:                                       ; preds = %i120, %cont11, %prologue, %i111, %cont4, %cont8
  %common.ret.op = phi i64 [ 0, %prologue ], [ %spec.select, %i120 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %i111 ], [ %call, %cont11 ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 1
  br i1 %cmp.not, label %i111, label %i120

cont4:                                            ; preds = %i111
  %head5 = tail call i64 @rt_head(ptr %0, i64 %tail)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %guard9 = tail call i64 @rt_enter(ptr %0)
  %trip10.not = icmp eq i64 %guard9, 0
  br i1 %trip10.not, label %cont11, label %common.ret

cont11:                                           ; preds = %cont8
  %call = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %2, i64 %head5)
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

declare i64 @rt_tick(ptr) local_unnamed_addr

declare i64 @rt_enter(ptr) local_unnamed_addr

declare void @rt_leave(ptr) local_unnamed_addr

declare i64 @rt_faulted(ptr) local_unnamed_addr

declare i64 @rt_trap(ptr, i64) local_unnamed_addr

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 4, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i132:                                             ; preds = %cont4
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %i171, label %common.ret

i136:                                             ; preds = %cont4
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i141, label %i162

i141:                                             ; preds = %i136
  %tail = tail call i64 @rt_tail(ptr %0, i64 %cons1)
  %guard13 = tail call i64 @rt_faulted(ptr %0)
  %trip14.not = icmp eq i64 %guard13, 0
  br i1 %trip14.not, label %cont15, label %common.ret

i145:                                             ; preds = %cont15
  %head = tail call i64 @rt_head(ptr %0, i64 %cons1)
  %guard19 = tail call i64 @rt_faulted(ptr %0)
  %trip20.not = icmp eq i64 %guard19, 0
  br i1 %trip20.not, label %cont21, label %common.ret

i152:                                             ; preds = %cont24
  %cons27 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 0)
  %guard28 = tail call i64 @rt_faulted(ptr %0)
  %trip29.not = icmp eq i64 %guard28, 0
  br i1 %trip29.not, label %cont30, label %common.ret

i158:                                             ; preds = %cont24
  %cons35 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard36 = tail call i64 @rt_faulted(ptr %0)
  %trip37.not = icmp eq i64 %guard36, 0
  br i1 %trip37.not, label %i171, label %common.ret

i162:                                             ; preds = %i136, %cont15
  %cons40 = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard41 = tail call i64 @rt_faulted(ptr %0)
  %trip42.not = icmp eq i64 %guard41, 0
  br i1 %trip42.not, label %cont43, label %common.ret

i171:                                             ; preds = %i158, %cont30, %i132, %"$list_find.12.exit"
  %r0.0 = phi i64 [ %common.ret.op.i, %"$list_find.12.exit" ], [ %cons35, %i158 ], [ %cons31, %cont30 ], [ %cons5, %i132 ]
  %cons50 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %i132, %i141, %i145, %cont21, %i152, %cont30, %i158, %i162, %cont43, %i171, %cont53, %"$option_and_then.26.exit", %"$option_unwrap_or.22.exit"
  %common.ret.op = phi i64 [ %common.ret.op.i94, %"$option_unwrap_or.22.exit" ], [ 0, %"$option_and_then.26.exit" ], [ 0, %cont53 ], [ 0, %i171 ], [ 0, %cont43 ], [ 0, %i162 ], [ 0, %i158 ], [ 0, %cont30 ], [ 0, %i152 ], [ 0, %cont21 ], [ 0, %i145 ], [ 0, %i141 ], [ 0, %i132 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 12, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %cons1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i136, label %i132

cont15:                                           ; preds = %i141
  %isempty16 = tail call i64 @rt_is_empty(ptr %0, i64 %tail)
  %1 = icmp eq i64 %isempty16, 0
  br i1 %1, label %i162, label %i145

cont21:                                           ; preds = %i145
  %guard22 = tail call i64 @rt_enter(ptr %0)
  %trip23.not = icmp eq i64 %guard22, 0
  br i1 %trip23.not, label %cont24, label %common.ret

cont24:                                           ; preds = %cont21
  %cmp.i = icmp slt i64 %head, 11
  tail call void @rt_leave(ptr %0)
  br i1 %cmp.i, label %i158, label %i152

cont30:                                           ; preds = %i152
  %cons31 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons27)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %i171, label %common.ret

cont43:                                           ; preds = %i162
  %guard44 = tail call i64 @rt_enter(ptr %0)
  %trip45.not = icmp eq i64 %guard44, 0
  br i1 %trip45.not, label %i55.i, label %common.ret

i55.i:                                            ; preds = %cont43, %cont13.i
  %r2.0.i = phi i64 [ %tail.i, %cont13.i ], [ %cons1, %cont43 ]
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0.i)
  %jz.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.not.i, label %i62.i, label %i81.i

i62.i:                                            ; preds = %i55.i
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r2.0.i)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %"$list_find.12.exit"

i72.i:                                            ; preds = %cont5.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %r2.0.i)
  %guard11.i = tail call i64 @rt_faulted(ptr %0)
  %trip12.not.i = icmp eq i64 %guard11.i, 0
  br i1 %trip12.not.i, label %cont13.i, label %"$list_find.12.exit"

i81.i:                                            ; preds = %cont5.i, %i55.i
  %guard18.i = tail call i64 @rt_enter(ptr %0)
  %trip19.not.i = icmp eq i64 %guard18.i, 0
  br i1 %trip19.not.i, label %cont20.i, label %"$list_find.12.exit"

cont.i:                                           ; preds = %i62.i
  %guard3.i = tail call i64 @rt_enter(ptr %0)
  %trip4.not.i = icmp eq i64 %guard3.i, 0
  br i1 %trip4.not.i, label %cont5.i, label %"$list_find.12.exit"

cont5.i:                                          ; preds = %cont.i
  %call.i = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %cons40, i64 %head.i)
  tail call void @rt_leave(ptr %0)
  %jz8.i = icmp eq i64 %call.i, 0
  br i1 %jz8.i, label %i72.i, label %i81.i

cont13.i:                                         ; preds = %i72.i
  %guard14.i = tail call i64 @rt_tick(ptr %0)
  %trip15.not.i = icmp eq i64 %guard14.i, 0
  br i1 %trip15.not.i, label %i55.i, label %"$list_find.12.exit"

cont20.i:                                         ; preds = %i81.i
  %isempty.i.i = tail call i64 @rt_is_empty(ptr %0, i64 %r2.0.i)
  %jz.i.i = icmp eq i64 %isempty.i.i, 0
  br i1 %jz.i.i, label %i9.i.i, label %i5.i.i

i5.i.i:                                           ; preds = %cont20.i
  %cons.i.i = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard.i.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i.i = icmp eq i64 %guard.i.i, 0
  br i1 %trip.not.i.i, label %i15.i.i, label %"$list_first.0.exit.i"

i9.i.i:                                           ; preds = %cont20.i
  %head.i.i = tail call i64 @rt_head(ptr %0, i64 %r2.0.i)
  %guard2.i.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i.i = icmp eq i64 %guard2.i.i, 0
  br i1 %trip3.not.i.i, label %cont4.i.i, label %"$list_first.0.exit.i"

i15.i.i:                                          ; preds = %cont8.i.i, %i5.i.i
  %rr.0.i.i = phi i64 [ %cons9.i.i, %cont8.i.i ], [ %cons.i.i, %i5.i.i ]
  br label %"$list_first.0.exit.i"

cont4.i.i:                                        ; preds = %i9.i.i
  %cons5.i.i = tail call i64 @rt_cons(ptr %0, i64 %head.i.i, i64 0)
  %guard6.i.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i.i = icmp eq i64 %guard6.i.i, 0
  br i1 %trip7.not.i.i, label %cont8.i.i, label %"$list_first.0.exit.i"

cont8.i.i:                                        ; preds = %cont4.i.i
  %cons9.i.i = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons5.i.i)
  %guard10.i.i = tail call i64 @rt_faulted(ptr %0)
  %trip11.not.i.i = icmp eq i64 %guard10.i.i, 0
  br i1 %trip11.not.i.i, label %i15.i.i, label %"$list_first.0.exit.i"

"$list_first.0.exit.i":                           ; preds = %cont8.i.i, %cont4.i.i, %i15.i.i, %i9.i.i, %i5.i.i
  %common.ret.op.i.i = phi i64 [ %rr.0.i.i, %i15.i.i ], [ 0, %cont8.i.i ], [ 0, %cont4.i.i ], [ 0, %i9.i.i ], [ 0, %i5.i.i ]
  tail call void @rt_leave(ptr %0)
  br label %"$list_find.12.exit"

"$list_find.12.exit":                             ; preds = %i62.i, %i72.i, %cont.i, %cont13.i, %i81.i, %"$list_first.0.exit.i"
  %common.ret.op.i = phi i64 [ %common.ret.op.i.i, %"$list_first.0.exit.i" ], [ 0, %i81.i ], [ 0, %cont13.i ], [ 0, %cont.i ], [ 0, %i72.i ], [ 0, %i62.i ]
  tail call void @rt_leave(ptr %0)
  br label %i171

cont53:                                           ; preds = %i171
  %guard54 = tail call i64 @rt_enter(ptr %0)
  %trip55.not = icmp eq i64 %guard54, 0
  br i1 %trip55.not, label %cont56, label %common.ret

cont56:                                           ; preds = %cont53
  %head.i81 = tail call i64 @rt_head(ptr %0, i64 %r0.0)
  %guard.i82 = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i83 = icmp eq i64 %guard.i82, 0
  br i1 %trip.not.i83, label %cont.i85, label %"$option_and_then.26.exit"

i111.i:                                           ; preds = %cont.i85
  %tail.i88 = tail call i64 @rt_tail(ptr %0, i64 %r0.0)
  %guard2.i = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i = icmp eq i64 %guard2.i, 0
  br i1 %trip3.not.i, label %cont4.i, label %"$option_and_then.26.exit"

i120.i:                                           ; preds = %cont.i85
  %cons.i = tail call i64 @rt_cons(ptr %0, i64 0, i64 0)
  %guard14.i86 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not.i87 = icmp eq i64 %guard14.i86, 0
  %spec.select.i = select i1 %trip15.not.i87, i64 %cons.i, i64 0
  br label %"$option_and_then.26.exit"

cont.i85:                                         ; preds = %cont56
  %cmp.not.i = icmp eq i64 %head.i81, 1
  br i1 %cmp.not.i, label %i111.i, label %i120.i

cont4.i:                                          ; preds = %i111.i
  %head5.i = tail call i64 @rt_head(ptr %0, i64 %tail.i88)
  %guard6.i = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i = icmp eq i64 %guard6.i, 0
  br i1 %trip7.not.i, label %cont8.i, label %"$option_and_then.26.exit"

cont8.i:                                          ; preds = %cont4.i
  %guard9.i = tail call i64 @rt_enter(ptr %0)
  %trip10.not.i = icmp eq i64 %guard9.i, 0
  br i1 %trip10.not.i, label %cont11.i, label %"$option_and_then.26.exit"

cont11.i:                                         ; preds = %cont8.i
  %call.i89 = tail call fastcc i64 @"$apply1.6"(ptr %0, i64 %cons50, i64 %head5.i)
  tail call void @rt_leave(ptr %0)
  br label %"$option_and_then.26.exit"

"$option_and_then.26.exit":                       ; preds = %cont56, %i111.i, %i120.i, %cont4.i, %cont8.i, %cont11.i
  %common.ret.op.i84 = phi i64 [ 0, %cont56 ], [ %spec.select.i, %i120.i ], [ 0, %cont8.i ], [ 0, %cont4.i ], [ 0, %i111.i ], [ %call.i89, %cont11.i ]
  tail call void @rt_leave(ptr %0)
  %guard61 = tail call i64 @rt_enter(ptr %0)
  %trip62.not = icmp eq i64 %guard61, 0
  br i1 %trip62.not, label %cont63, label %common.ret

cont63:                                           ; preds = %"$option_and_then.26.exit"
  %head.i90 = tail call i64 @rt_head(ptr %0, i64 %common.ret.op.i84)
  %guard.i91 = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i92 = icmp eq i64 %guard.i91, 0
  %cmp.not.i93 = icmp eq i64 %head.i90, 1
  %or.cond.i = select i1 %trip.not.i92, i1 %cmp.not.i93, i1 false
  br i1 %or.cond.i, label %i95.i, label %"$option_unwrap_or.22.exit"

i95.i:                                            ; preds = %cont63
  %tail.i95 = tail call i64 @rt_tail(ptr %0, i64 %common.ret.op.i84)
  %guard2.i96 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not.i97 = icmp eq i64 %guard2.i96, 0
  br i1 %trip3.not.i97, label %cont4.i98, label %"$option_unwrap_or.22.exit"

cont4.i98:                                        ; preds = %i95.i
  %head5.i99 = tail call i64 @rt_head(ptr %0, i64 %tail.i95)
  %guard6.i100 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not.i101 = icmp eq i64 %guard6.i100, 0
  %spec.select.i102 = select i1 %trip7.not.i101, i64 %head5.i99, i64 0
  br label %"$option_unwrap_or.22.exit"

"$option_unwrap_or.22.exit":                      ; preds = %cont63, %i95.i, %cont4.i98
  %common.ret.op.i94 = phi i64 [ 0, %cont63 ], [ %spec.select.i102, %cont4.i98 ], [ 0, %i95.i ]
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) unnamed_addr #1 {
prologue:
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i30:                                              ; preds = %cont
  %guard1 = tail call i64 @rt_enter(ptr %0)
  %trip2.not = icmp eq i64 %guard1, 0
  br i1 %trip2.not, label %cont3, label %common.ret

i34:                                              ; preds = %cont
  %head6 = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard7 = tail call i64 @rt_faulted(ptr %0)
  %trip8.not = icmp eq i64 %guard7, 0
  br i1 %trip8.not, label %cont9, label %common.ret

i39:                                              ; preds = %cont9
  %addo = tail call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %2, i64 3)
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i48:                                              ; preds = %cont9
  %head23 = tail call i64 @rt_head(ptr %0, i64 0)
  %guard24 = tail call i64 @rt_faulted(ptr %0)
  %trip25.not = icmp eq i64 %guard24, 0
  br i1 %trip25.not, label %i50, label %common.ret

common.ret:                                       ; preds = %prologue, %i30, %i34, %trap, %cont14, %cont18, %i48, %i50
  %common.ret.op = phi i64 [ %rr.0, %i50 ], [ 0, %i48 ], [ 0, %cont18 ], [ 0, %cont14 ], [ 0, %trap ], [ 0, %i34 ], [ 0, %i30 ], [ 0, %prologue ]
  ret i64 %common.ret.op

i50:                                              ; preds = %i48, %cont18, %cont3
  %rr.0 = phi i64 [ %head23, %i48 ], [ %cons19, %cont18 ], [ %cmpw.i, %cont3 ]
  br label %common.ret

cont:                                             ; preds = %prologue
  %cmp.not = icmp eq i64 %head, 0
  br i1 %cmp.not, label %i30, label %i34

cont3:                                            ; preds = %i30
  %cmp.i = icmp sgt i64 %2, 10
  %cmpw.i = zext i1 %cmp.i to i64
  tail call void @rt_leave(ptr %0)
  br label %i50

cont9:                                            ; preds = %i34
  %cmp10.not = icmp eq i64 %head6, 1
  br i1 %cmp10.not, label %i39, label %i48

trap:                                             ; preds = %i39
  %trap15 = tail call i64 @rt_trap(ptr %0, i64 0)
  br label %common.ret

cont14:                                           ; preds = %i39
  %res = extractvalue { i64, i1 } %addo, 0
  %cons = tail call i64 @rt_cons(ptr %0, i64 %res, i64 0)
  %guard16 = tail call i64 @rt_faulted(ptr %0)
  %trip17.not = icmp eq i64 %guard16, 0
  br i1 %trip17.not, label %cont18, label %common.ret

cont18:                                           ; preds = %cont14
  %cons19 = tail call i64 @rt_cons(ptr %0, i64 1, i64 %cons)
  %guard20 = tail call i64 @rt_faulted(ptr %0)
  %trip21.not = icmp eq i64 %guard20, 0
  br i1 %trip21.not, label %i50, label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
