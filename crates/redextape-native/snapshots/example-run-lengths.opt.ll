;; example-run-lengths
;; source:
;;   fn encode(xs) {
;;       match xs {
;;           [] => [],
;;           [n, rest @ ..] => match encode(rest) {
;;               [(m, k), runs @ ..] if n == m => cons((m, k + 1), runs),
;;               runs => cons((n, 1), runs),
;;           }
;;       }
;;   }
;;
;;   encode([7, 7, 7, 2, 5, 5])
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont23
  %common.ret.op = phi i64 [ %call, %cont23 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %guard21 = tail call i64 @rt_enter(ptr %0)
  %trip22.not = icmp eq i64 %guard21, 0
  br i1 %trip22.not, label %cont23, label %common.ret

cont23:                                           ; preds = %cont20
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %cons17)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @encode.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i8, label %i61

i8:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i21:                                              ; preds = %cont8
  %head13 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

i34:                                              ; preds = %cont34
  %head37 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard38 = tail call i64 @rt_faulted(ptr %0)
  %trip39.not = icmp eq i64 %guard38, 0
  br i1 %trip39.not, label %cont40, label %common.ret

i53:                                              ; preds = %cont8, %cont34
  %cons72 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard73 = tail call i64 @rt_faulted(ptr %0)
  %trip74.not = icmp eq i64 %guard73, 0
  br i1 %trip74.not, label %cont75, label %common.ret

common.ret:                                       ; preds = %i8, %cont, %cont5, %i21, %cont16, %cont20, %cont25, %cont29, %i34, %cont40, %cont44, %cont49, %cont53, %cont58, %cont61, %cont65, %i53, %cont75, %cont79, %i61
  %common.ret.op = phi i64 [ %rr.0, %i61 ], [ 0, %cont79 ], [ 0, %cont75 ], [ 0, %i53 ], [ 0, %cont65 ], [ 0, %cont61 ], [ 0, %cont58 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont44 ], [ 0, %cont40 ], [ 0, %i34 ], [ 0, %cont29 ], [ 0, %cont25 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %i21 ], [ 0, %cont5 ], [ 0, %cont ], [ 0, %i8 ]
  ret i64 %common.ret.op

i61:                                              ; preds = %prologue, %cont79, %cont65
  %rr.0 = phi i64 [ %cons80, %cont79 ], [ %cons66, %cont65 ], [ 0, %prologue ]
  br label %common.ret

cont:                                             ; preds = %i8
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %call)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i21, label %i53

cont16:                                           ; preds = %i21
  %head17 = tail call i64 @rt_head(ptr %0, i64 %head13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %tail22 = tail call i64 @rt_tail(ptr %0, i64 %head13)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont20
  %head26 = tail call i64 @rt_head(ptr %0, i64 %tail22)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

cont29:                                           ; preds = %cont25
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %cmp.not = icmp eq i64 %head, %head17
  br i1 %cmp.not, label %i34, label %i53

cont40:                                           ; preds = %i34
  %head41 = tail call i64 @rt_head(ptr %0, i64 %head37)
  %guard42 = tail call i64 @rt_faulted(ptr %0)
  %trip43.not = icmp eq i64 %guard42, 0
  br i1 %trip43.not, label %cont44, label %common.ret

cont44:                                           ; preds = %cont40
  %tail46 = tail call i64 @rt_tail(ptr %0, i64 %head37)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont44
  %head50 = tail call i64 @rt_head(ptr %0, i64 %tail46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %tail55 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard56 = tail call i64 @rt_faulted(ptr %0)
  %trip57.not = icmp eq i64 %guard56, 0
  br i1 %trip57.not, label %cont58, label %common.ret

cont58:                                           ; preds = %cont53
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %head50, i64 1)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %sadd, i64 0)
  %guard59 = tail call i64 @rt_faulted(ptr %0)
  %trip60.not = icmp eq i64 %guard59, 0
  br i1 %trip60.not, label %cont61, label %common.ret

cont61:                                           ; preds = %cont58
  %cons62 = tail call i64 @rt_cons(ptr %0, i64 %head41, i64 %cons)
  %guard63 = tail call i64 @rt_faulted(ptr %0)
  %trip64.not = icmp eq i64 %guard63, 0
  br i1 %trip64.not, label %cont65, label %common.ret

cont65:                                           ; preds = %cont61
  %cons66 = tail call i64 @rt_cons(ptr %0, i64 %cons62, i64 %tail55)
  %guard67 = tail call i64 @rt_faulted(ptr %0)
  %trip68.not = icmp eq i64 %guard67, 0
  br i1 %trip68.not, label %i61, label %common.ret

cont75:                                           ; preds = %i53
  %cons76 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 %cons72)
  %guard77 = tail call i64 @rt_faulted(ptr %0)
  %trip78.not = icmp eq i64 %guard77, 0
  br i1 %trip78.not, label %cont79, label %common.ret

cont79:                                           ; preds = %cont75
  %cons80 = tail call i64 @rt_cons(ptr %0, i64 %cons76, i64 %call)
  %guard81 = tail call i64 @rt_faulted(ptr %0)
  %trip82.not = icmp eq i64 %guard81, 0
  br i1 %trip82.not, label %i61, label %common.ret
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont23
  %common.ret.op = phi i64 [ %call, %cont23 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %guard21 = tail call i64 @rt_enter(ptr %0)
  %trip22.not = icmp eq i64 %guard21, 0
  br i1 %trip22.not, label %cont23, label %common.ret

cont23:                                           ; preds = %cont20
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %cons17)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @encode.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i8, label %i61

i8:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i21:                                              ; preds = %cont8
  %head13 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

i34:                                              ; preds = %cont34
  %head37 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard38 = tail call i64 @rt_faulted(ptr %0)
  %trip39.not = icmp eq i64 %guard38, 0
  br i1 %trip39.not, label %cont40, label %common.ret

i53:                                              ; preds = %cont8, %cont34
  %cons72 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard73 = tail call i64 @rt_faulted(ptr %0)
  %trip74.not = icmp eq i64 %guard73, 0
  br i1 %trip74.not, label %cont75, label %common.ret

common.ret:                                       ; preds = %i8, %cont, %cont5, %i21, %cont16, %cont20, %cont25, %cont29, %i34, %cont40, %cont44, %cont49, %cont53, %cont58, %cont61, %cont65, %i53, %cont75, %cont79, %i61
  %common.ret.op = phi i64 [ %rr.0, %i61 ], [ 0, %cont79 ], [ 0, %cont75 ], [ 0, %i53 ], [ 0, %cont65 ], [ 0, %cont61 ], [ 0, %cont58 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont44 ], [ 0, %cont40 ], [ 0, %i34 ], [ 0, %cont29 ], [ 0, %cont25 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %i21 ], [ 0, %cont5 ], [ 0, %cont ], [ 0, %i8 ]
  ret i64 %common.ret.op

i61:                                              ; preds = %prologue, %cont79, %cont65
  %rr.0 = phi i64 [ %cons80, %cont79 ], [ %cons66, %cont65 ], [ 0, %prologue ]
  br label %common.ret

cont:                                             ; preds = %i8
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %call)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i21, label %i53

cont16:                                           ; preds = %i21
  %head17 = tail call i64 @rt_head(ptr %0, i64 %head13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %tail22 = tail call i64 @rt_tail(ptr %0, i64 %head13)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont20
  %head26 = tail call i64 @rt_head(ptr %0, i64 %tail22)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

cont29:                                           ; preds = %cont25
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %cmp.not = icmp eq i64 %head, %head17
  br i1 %cmp.not, label %i34, label %i53

cont40:                                           ; preds = %i34
  %head41 = tail call i64 @rt_head(ptr %0, i64 %head37)
  %guard42 = tail call i64 @rt_faulted(ptr %0)
  %trip43.not = icmp eq i64 %guard42, 0
  br i1 %trip43.not, label %cont44, label %common.ret

cont44:                                           ; preds = %cont40
  %tail46 = tail call i64 @rt_tail(ptr %0, i64 %head37)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont44
  %head50 = tail call i64 @rt_head(ptr %0, i64 %tail46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %tail55 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard56 = tail call i64 @rt_faulted(ptr %0)
  %trip57.not = icmp eq i64 %guard56, 0
  br i1 %trip57.not, label %cont58, label %common.ret

cont58:                                           ; preds = %cont53
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %head50, i64 1)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %sadd, i64 0)
  %guard59 = tail call i64 @rt_faulted(ptr %0)
  %trip60.not = icmp eq i64 %guard59, 0
  br i1 %trip60.not, label %cont61, label %common.ret

cont61:                                           ; preds = %cont58
  %cons62 = tail call i64 @rt_cons(ptr %0, i64 %head41, i64 %cons)
  %guard63 = tail call i64 @rt_faulted(ptr %0)
  %trip64.not = icmp eq i64 %guard63, 0
  br i1 %trip64.not, label %cont65, label %common.ret

cont65:                                           ; preds = %cont61
  %cons66 = tail call i64 @rt_cons(ptr %0, i64 %cons62, i64 %tail55)
  %guard67 = tail call i64 @rt_faulted(ptr %0)
  %trip68.not = icmp eq i64 %guard67, 0
  br i1 %trip68.not, label %i61, label %common.ret

cont75:                                           ; preds = %i53
  %cons76 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 %cons72)
  %guard77 = tail call i64 @rt_faulted(ptr %0)
  %trip78.not = icmp eq i64 %guard77, 0
  br i1 %trip78.not, label %cont79, label %common.ret

cont79:                                           ; preds = %cont75
  %cons80 = tail call i64 @rt_cons(ptr %0, i64 %cons76, i64 %call)
  %guard81 = tail call i64 @rt_faulted(ptr %0)
  %trip82.not = icmp eq i64 %guard81, 0
  br i1 %trip82.not, label %i61, label %common.ret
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont23
  %common.ret.op = phi i64 [ %call, %cont23 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %guard21 = tail call i64 @rt_enter(ptr %0)
  %trip22.not = icmp eq i64 %guard21, 0
  br i1 %trip22.not, label %cont23, label %common.ret

cont23:                                           ; preds = %cont20
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %cons17)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

define private fastcc i64 @encode.0(ptr %0, i64 %1) unnamed_addr {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i8, label %i61

i8:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i21:                                              ; preds = %cont8
  %head13 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

i34:                                              ; preds = %cont34
  %head37 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard38 = tail call i64 @rt_faulted(ptr %0)
  %trip39.not = icmp eq i64 %guard38, 0
  br i1 %trip39.not, label %cont40, label %common.ret

i53:                                              ; preds = %cont8, %cont34
  %cons72 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard73 = tail call i64 @rt_faulted(ptr %0)
  %trip74.not = icmp eq i64 %guard73, 0
  br i1 %trip74.not, label %cont75, label %common.ret

common.ret:                                       ; preds = %i8, %cont, %cont5, %i21, %cont16, %cont20, %cont25, %cont29, %i34, %cont40, %cont44, %cont49, %cont53, %cont58, %cont61, %cont65, %i53, %cont75, %cont79, %i61
  %common.ret.op = phi i64 [ %rr.0, %i61 ], [ 0, %cont79 ], [ 0, %cont75 ], [ 0, %i53 ], [ 0, %cont65 ], [ 0, %cont61 ], [ 0, %cont58 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont44 ], [ 0, %cont40 ], [ 0, %i34 ], [ 0, %cont29 ], [ 0, %cont25 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %i21 ], [ 0, %cont5 ], [ 0, %cont ], [ 0, %i8 ]
  ret i64 %common.ret.op

i61:                                              ; preds = %prologue, %cont79, %cont65
  %rr.0 = phi i64 [ %cons80, %cont79 ], [ %cons66, %cont65 ], [ 0, %prologue ]
  br label %common.ret

cont:                                             ; preds = %i8
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %call)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i21, label %i53

cont16:                                           ; preds = %i21
  %head17 = tail call i64 @rt_head(ptr %0, i64 %head13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %tail22 = tail call i64 @rt_tail(ptr %0, i64 %head13)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont20
  %head26 = tail call i64 @rt_head(ptr %0, i64 %tail22)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

cont29:                                           ; preds = %cont25
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %cmp.not = icmp eq i64 %head, %head17
  br i1 %cmp.not, label %i34, label %i53

cont40:                                           ; preds = %i34
  %head41 = tail call i64 @rt_head(ptr %0, i64 %head37)
  %guard42 = tail call i64 @rt_faulted(ptr %0)
  %trip43.not = icmp eq i64 %guard42, 0
  br i1 %trip43.not, label %cont44, label %common.ret

cont44:                                           ; preds = %cont40
  %tail46 = tail call i64 @rt_tail(ptr %0, i64 %head37)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont44
  %head50 = tail call i64 @rt_head(ptr %0, i64 %tail46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %tail55 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard56 = tail call i64 @rt_faulted(ptr %0)
  %trip57.not = icmp eq i64 %guard56, 0
  br i1 %trip57.not, label %cont58, label %common.ret

cont58:                                           ; preds = %cont53
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %head50, i64 1)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %sadd, i64 0)
  %guard59 = tail call i64 @rt_faulted(ptr %0)
  %trip60.not = icmp eq i64 %guard59, 0
  br i1 %trip60.not, label %cont61, label %common.ret

cont61:                                           ; preds = %cont58
  %cons62 = tail call i64 @rt_cons(ptr %0, i64 %head41, i64 %cons)
  %guard63 = tail call i64 @rt_faulted(ptr %0)
  %trip64.not = icmp eq i64 %guard63, 0
  br i1 %trip64.not, label %cont65, label %common.ret

cont65:                                           ; preds = %cont61
  %cons66 = tail call i64 @rt_cons(ptr %0, i64 %cons62, i64 %tail55)
  %guard67 = tail call i64 @rt_faulted(ptr %0)
  %trip68.not = icmp eq i64 %guard67, 0
  br i1 %trip68.not, label %i61, label %common.ret

cont75:                                           ; preds = %i53
  %cons76 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 %cons72)
  %guard77 = tail call i64 @rt_faulted(ptr %0)
  %trip78.not = icmp eq i64 %guard77, 0
  br i1 %trip78.not, label %cont79, label %common.ret

cont79:                                           ; preds = %cont75
  %cons80 = tail call i64 @rt_cons(ptr %0, i64 %cons76, i64 %call)
  %guard81 = tail call i64 @rt_faulted(ptr %0)
  %trip82.not = icmp eq i64 %guard81, 0
  br i1 %trip82.not, label %i61, label %common.ret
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont23
  %common.ret.op = phi i64 [ %call, %cont23 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %guard21 = tail call i64 @rt_enter(ptr %0)
  %trip22.not = icmp eq i64 %guard21, 0
  br i1 %trip22.not, label %cont23, label %common.ret

cont23:                                           ; preds = %cont20
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %cons17)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: optsize
define private fastcc i64 @encode.0(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i8, label %i61

i8:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i21:                                              ; preds = %cont8
  %head13 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

i34:                                              ; preds = %cont34
  %head37 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard38 = tail call i64 @rt_faulted(ptr %0)
  %trip39.not = icmp eq i64 %guard38, 0
  br i1 %trip39.not, label %cont40, label %common.ret

i53:                                              ; preds = %cont8, %cont34
  %cons72 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard73 = tail call i64 @rt_faulted(ptr %0)
  %trip74.not = icmp eq i64 %guard73, 0
  br i1 %trip74.not, label %cont75, label %common.ret

common.ret:                                       ; preds = %i8, %cont, %cont5, %i21, %cont16, %cont20, %cont25, %cont29, %i34, %cont40, %cont44, %cont49, %cont53, %cont58, %cont61, %cont65, %i53, %cont75, %cont79, %i61
  %common.ret.op = phi i64 [ %rr.0, %i61 ], [ 0, %cont79 ], [ 0, %cont75 ], [ 0, %i53 ], [ 0, %cont65 ], [ 0, %cont61 ], [ 0, %cont58 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont44 ], [ 0, %cont40 ], [ 0, %i34 ], [ 0, %cont29 ], [ 0, %cont25 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %i21 ], [ 0, %cont5 ], [ 0, %cont ], [ 0, %i8 ]
  ret i64 %common.ret.op

i61:                                              ; preds = %prologue, %cont79, %cont65
  %rr.0 = phi i64 [ %cons80, %cont79 ], [ %cons66, %cont65 ], [ 0, %prologue ]
  br label %common.ret

cont:                                             ; preds = %i8
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %call)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i21, label %i53

cont16:                                           ; preds = %i21
  %head17 = tail call i64 @rt_head(ptr %0, i64 %head13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %tail22 = tail call i64 @rt_tail(ptr %0, i64 %head13)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont20
  %head26 = tail call i64 @rt_head(ptr %0, i64 %tail22)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

cont29:                                           ; preds = %cont25
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %cmp.not = icmp eq i64 %head, %head17
  br i1 %cmp.not, label %i34, label %i53

cont40:                                           ; preds = %i34
  %head41 = tail call i64 @rt_head(ptr %0, i64 %head37)
  %guard42 = tail call i64 @rt_faulted(ptr %0)
  %trip43.not = icmp eq i64 %guard42, 0
  br i1 %trip43.not, label %cont44, label %common.ret

cont44:                                           ; preds = %cont40
  %tail46 = tail call i64 @rt_tail(ptr %0, i64 %head37)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont44
  %head50 = tail call i64 @rt_head(ptr %0, i64 %tail46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %tail55 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard56 = tail call i64 @rt_faulted(ptr %0)
  %trip57.not = icmp eq i64 %guard56, 0
  br i1 %trip57.not, label %cont58, label %common.ret

cont58:                                           ; preds = %cont53
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %head50, i64 1)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %sadd, i64 0)
  %guard59 = tail call i64 @rt_faulted(ptr %0)
  %trip60.not = icmp eq i64 %guard59, 0
  br i1 %trip60.not, label %cont61, label %common.ret

cont61:                                           ; preds = %cont58
  %cons62 = tail call i64 @rt_cons(ptr %0, i64 %head41, i64 %cons)
  %guard63 = tail call i64 @rt_faulted(ptr %0)
  %trip64.not = icmp eq i64 %guard63, 0
  br i1 %trip64.not, label %cont65, label %common.ret

cont65:                                           ; preds = %cont61
  %cons66 = tail call i64 @rt_cons(ptr %0, i64 %cons62, i64 %tail55)
  %guard67 = tail call i64 @rt_faulted(ptr %0)
  %trip68.not = icmp eq i64 %guard67, 0
  br i1 %trip68.not, label %i61, label %common.ret

cont75:                                           ; preds = %i53
  %cons76 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 %cons72)
  %guard77 = tail call i64 @rt_faulted(ptr %0)
  %trip78.not = icmp eq i64 %guard77, 0
  br i1 %trip78.not, label %cont79, label %common.ret

cont79:                                           ; preds = %cont75
  %cons80 = tail call i64 @rt_cons(ptr %0, i64 %cons76, i64 %call)
  %guard81 = tail call i64 @rt_faulted(ptr %0)
  %trip82.not = icmp eq i64 %guard81, 0
  br i1 %trip82.not, label %i61, label %common.ret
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
  %cons = tail call i64 @rt_cons(ptr %0, i64 5, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %cont8, %cont12, %cont16, %cont20, %cont23
  %common.ret.op = phi i64 [ %call, %cont23 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %cont12 ], [ 0, %cont8 ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 5, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %cons5 = tail call i64 @rt_cons(ptr %0, i64 2, i64 %cons1)
  %guard6 = tail call i64 @rt_faulted(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont4
  %cons9 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons5)
  %guard10 = tail call i64 @rt_faulted(ptr %0)
  %trip11.not = icmp eq i64 %guard10, 0
  br i1 %trip11.not, label %cont12, label %common.ret

cont12:                                           ; preds = %cont8
  %cons13 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons9)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

cont16:                                           ; preds = %cont12
  %cons17 = tail call i64 @rt_cons(ptr %0, i64 7, i64 %cons13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %guard21 = tail call i64 @rt_enter(ptr %0)
  %trip22.not = icmp eq i64 %guard21, 0
  br i1 %trip22.not, label %cont23, label %common.ret

cont23:                                           ; preds = %cont20
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %cons17)
  tail call void @rt_leave(ptr %0)
  br label %common.ret
}

; Function Attrs: minsize optsize
define private fastcc i64 @encode.0(ptr %0, i64 %1) unnamed_addr #1 {
prologue:
  %isempty = tail call i64 @rt_is_empty(ptr %0, i64 %1)
  %jz = icmp eq i64 %isempty, 0
  br i1 %jz, label %i8, label %i61

i8:                                               ; preds = %prologue
  %head = tail call i64 @rt_head(ptr %0, i64 %1)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

i21:                                              ; preds = %cont8
  %head13 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard14 = tail call i64 @rt_faulted(ptr %0)
  %trip15.not = icmp eq i64 %guard14, 0
  br i1 %trip15.not, label %cont16, label %common.ret

i34:                                              ; preds = %cont34
  %head37 = tail call i64 @rt_head(ptr %0, i64 %call)
  %guard38 = tail call i64 @rt_faulted(ptr %0)
  %trip39.not = icmp eq i64 %guard38, 0
  br i1 %trip39.not, label %cont40, label %common.ret

i53:                                              ; preds = %cont8, %cont34
  %cons72 = tail call i64 @rt_cons(ptr %0, i64 1, i64 0)
  %guard73 = tail call i64 @rt_faulted(ptr %0)
  %trip74.not = icmp eq i64 %guard73, 0
  br i1 %trip74.not, label %cont75, label %common.ret

common.ret:                                       ; preds = %i8, %cont, %cont5, %i21, %cont16, %cont20, %cont25, %cont29, %i34, %cont40, %cont44, %cont49, %cont53, %cont58, %cont61, %cont65, %i53, %cont75, %cont79, %i61
  %common.ret.op = phi i64 [ %rr.0, %i61 ], [ 0, %cont79 ], [ 0, %cont75 ], [ 0, %i53 ], [ 0, %cont65 ], [ 0, %cont61 ], [ 0, %cont58 ], [ 0, %cont53 ], [ 0, %cont49 ], [ 0, %cont44 ], [ 0, %cont40 ], [ 0, %i34 ], [ 0, %cont29 ], [ 0, %cont25 ], [ 0, %cont20 ], [ 0, %cont16 ], [ 0, %i21 ], [ 0, %cont5 ], [ 0, %cont ], [ 0, %i8 ]
  ret i64 %common.ret.op

i61:                                              ; preds = %prologue, %cont79, %cont65
  %rr.0 = phi i64 [ %cons80, %cont79 ], [ %cons66, %cont65 ], [ 0, %prologue ]
  br label %common.ret

cont:                                             ; preds = %i8
  %tail = tail call i64 @rt_tail(ptr %0, i64 %1)
  %guard3 = tail call i64 @rt_faulted(ptr %0)
  %trip4.not = icmp eq i64 %guard3, 0
  br i1 %trip4.not, label %cont5, label %common.ret

cont5:                                            ; preds = %cont
  %guard6 = tail call i64 @rt_enter(ptr %0)
  %trip7.not = icmp eq i64 %guard6, 0
  br i1 %trip7.not, label %cont8, label %common.ret

cont8:                                            ; preds = %cont5
  %call = tail call fastcc i64 @encode.0(ptr %0, i64 %tail)
  tail call void @rt_leave(ptr %0)
  %isempty10 = tail call i64 @rt_is_empty(ptr %0, i64 %call)
  %jz11 = icmp eq i64 %isempty10, 0
  br i1 %jz11, label %i21, label %i53

cont16:                                           ; preds = %i21
  %head17 = tail call i64 @rt_head(ptr %0, i64 %head13)
  %guard18 = tail call i64 @rt_faulted(ptr %0)
  %trip19.not = icmp eq i64 %guard18, 0
  br i1 %trip19.not, label %cont20, label %common.ret

cont20:                                           ; preds = %cont16
  %tail22 = tail call i64 @rt_tail(ptr %0, i64 %head13)
  %guard23 = tail call i64 @rt_faulted(ptr %0)
  %trip24.not = icmp eq i64 %guard23, 0
  br i1 %trip24.not, label %cont25, label %common.ret

cont25:                                           ; preds = %cont20
  %head26 = tail call i64 @rt_head(ptr %0, i64 %tail22)
  %guard27 = tail call i64 @rt_faulted(ptr %0)
  %trip28.not = icmp eq i64 %guard27, 0
  br i1 %trip28.not, label %cont29, label %common.ret

cont29:                                           ; preds = %cont25
  %tail31 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard32 = tail call i64 @rt_faulted(ptr %0)
  %trip33.not = icmp eq i64 %guard32, 0
  br i1 %trip33.not, label %cont34, label %common.ret

cont34:                                           ; preds = %cont29
  %cmp.not = icmp eq i64 %head, %head17
  br i1 %cmp.not, label %i34, label %i53

cont40:                                           ; preds = %i34
  %head41 = tail call i64 @rt_head(ptr %0, i64 %head37)
  %guard42 = tail call i64 @rt_faulted(ptr %0)
  %trip43.not = icmp eq i64 %guard42, 0
  br i1 %trip43.not, label %cont44, label %common.ret

cont44:                                           ; preds = %cont40
  %tail46 = tail call i64 @rt_tail(ptr %0, i64 %head37)
  %guard47 = tail call i64 @rt_faulted(ptr %0)
  %trip48.not = icmp eq i64 %guard47, 0
  br i1 %trip48.not, label %cont49, label %common.ret

cont49:                                           ; preds = %cont44
  %head50 = tail call i64 @rt_head(ptr %0, i64 %tail46)
  %guard51 = tail call i64 @rt_faulted(ptr %0)
  %trip52.not = icmp eq i64 %guard51, 0
  br i1 %trip52.not, label %cont53, label %common.ret

cont53:                                           ; preds = %cont49
  %tail55 = tail call i64 @rt_tail(ptr %0, i64 %call)
  %guard56 = tail call i64 @rt_faulted(ptr %0)
  %trip57.not = icmp eq i64 %guard56, 0
  br i1 %trip57.not, label %cont58, label %common.ret

cont58:                                           ; preds = %cont53
  %sadd = tail call i64 @llvm.uadd.sat.i64(i64 %head50, i64 1)
  %cons = tail call i64 @rt_cons(ptr %0, i64 %sadd, i64 0)
  %guard59 = tail call i64 @rt_faulted(ptr %0)
  %trip60.not = icmp eq i64 %guard59, 0
  br i1 %trip60.not, label %cont61, label %common.ret

cont61:                                           ; preds = %cont58
  %cons62 = tail call i64 @rt_cons(ptr %0, i64 %head41, i64 %cons)
  %guard63 = tail call i64 @rt_faulted(ptr %0)
  %trip64.not = icmp eq i64 %guard63, 0
  br i1 %trip64.not, label %cont65, label %common.ret

cont65:                                           ; preds = %cont61
  %cons66 = tail call i64 @rt_cons(ptr %0, i64 %cons62, i64 %tail55)
  %guard67 = tail call i64 @rt_faulted(ptr %0)
  %trip68.not = icmp eq i64 %guard67, 0
  br i1 %trip68.not, label %i61, label %common.ret

cont75:                                           ; preds = %i53
  %cons76 = tail call i64 @rt_cons(ptr %0, i64 %head, i64 %cons72)
  %guard77 = tail call i64 @rt_faulted(ptr %0)
  %trip78.not = icmp eq i64 %guard77, 0
  br i1 %trip78.not, label %cont79, label %common.ret

cont79:                                           ; preds = %cont75
  %cons80 = tail call i64 @rt_cons(ptr %0, i64 %cons76, i64 %call)
  %guard81 = tail call i64 @rt_faulted(ptr %0)
  %trip82.not = icmp eq i64 %guard81, 0
  br i1 %trip82.not, label %i61, label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
