;; example-parse-digits
;; source:
;;   // Read a string of digits as a number.
;;   fn parse(s) {
;;       let mut n = 0;
;;       for c in chars(s) {
;;           n = n * 10 + (code(c) - code('0'));
;;       }
;;       n
;;   }
;;
;;   parse("42") == 42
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 50, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %parse.0.exit
  %common.ret.op = phi i64 [ %cmpw, %parse.0.exit ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 52, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard5 = tail call i64 @rt_enter(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %i4.i, label %common.ret

i4.i:                                             ; preds = %cont4, %cont6.i
  %r1.0.i = phi i64 [ %sadd.i, %cont6.i ], [ 0, %cont4 ]
  %r3.0.i = phi i64 [ %tail.i, %cont6.i ], [ %cons1, %cont4 ]
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r3.0.i)
  %jz.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.not.i, label %i11.i, label %parse.0.exit

i11.i:                                            ; preds = %i4.i
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r3.0.i)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %parse.0.exit

cont.i:                                           ; preds = %i11.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %r3.0.i)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %cont6.i, label %parse.0.exit

cont6.i:                                          ; preds = %cont.i
  %ssub.i = tail call i64 @llvm.usub.sat.i64(i64 %head.i, i64 48)
  %mulo.i = tail call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r1.0.i, i64 10)
  %prod.i = extractvalue { i64, i1 } %mulo.i, 0
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  %1 = tail call i64 @llvm.uadd.sat.i64(i64 %prod.i, i64 %ssub.i)
  %sadd.i = select i1 %ovf.i, i64 -1, i64 %1
  %guard7.i = tail call i64 @rt_tick(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %i4.i, label %parse.0.exit

parse.0.exit:                                     ; preds = %i4.i, %i11.i, %cont.i, %cont6.i
  %common.ret.op.i = phi i64 [ 0, %i11.i ], [ 0, %cont6.i ], [ 0, %cont.i ], [ %r1.0.i, %i4.i ]
  tail call void @rt_leave(ptr %0)
  %cmp = icmp eq i64 %common.ret.op.i, 42
  %cmpw = zext i1 %cmp to i64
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 50, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %parse.0.exit
  %common.ret.op = phi i64 [ %cmpw, %parse.0.exit ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 52, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard5 = tail call i64 @rt_enter(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %i4.i, label %common.ret

i4.i:                                             ; preds = %cont4, %cont6.i
  %r1.0.i = phi i64 [ %sadd.i, %cont6.i ], [ 0, %cont4 ]
  %r3.0.i = phi i64 [ %tail.i, %cont6.i ], [ %cons1, %cont4 ]
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r3.0.i)
  %jz.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.not.i, label %i11.i, label %parse.0.exit

i11.i:                                            ; preds = %i4.i
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r3.0.i)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %parse.0.exit

cont.i:                                           ; preds = %i11.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %r3.0.i)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %cont6.i, label %parse.0.exit

cont6.i:                                          ; preds = %cont.i
  %ssub.i = tail call i64 @llvm.usub.sat.i64(i64 %head.i, i64 48)
  %mulo.i = tail call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r1.0.i, i64 10)
  %prod.i = extractvalue { i64, i1 } %mulo.i, 0
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  %1 = tail call i64 @llvm.uadd.sat.i64(i64 %prod.i, i64 %ssub.i)
  %sadd.i = select i1 %ovf.i, i64 -1, i64 %1
  %guard7.i = tail call i64 @rt_tick(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %i4.i, label %parse.0.exit

parse.0.exit:                                     ; preds = %i4.i, %i11.i, %cont.i, %cont6.i
  %common.ret.op.i = phi i64 [ 0, %i11.i ], [ 0, %cont6.i ], [ 0, %cont.i ], [ %r1.0.i, %i4.i ]
  tail call void @rt_leave(ptr %0)
  %cmp = icmp eq i64 %common.ret.op.i, 42
  %cmpw = zext i1 %cmp to i64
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 50, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %parse.0.exit
  %common.ret.op = phi i64 [ %cmpw, %parse.0.exit ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 52, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard5 = tail call i64 @rt_enter(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %i4.i, label %common.ret

i4.i:                                             ; preds = %cont4, %cont6.i
  %r1.0.i = phi i64 [ %sadd.i, %cont6.i ], [ 0, %cont4 ]
  %r3.0.i = phi i64 [ %tail.i, %cont6.i ], [ %cons1, %cont4 ]
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r3.0.i)
  %jz.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.not.i, label %i11.i, label %parse.0.exit

i11.i:                                            ; preds = %i4.i
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r3.0.i)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %parse.0.exit

cont.i:                                           ; preds = %i11.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %r3.0.i)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %cont6.i, label %parse.0.exit

cont6.i:                                          ; preds = %cont.i
  %ssub.i = tail call i64 @llvm.usub.sat.i64(i64 %head.i, i64 48)
  %mulo.i = tail call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r1.0.i, i64 10)
  %prod.i = extractvalue { i64, i1 } %mulo.i, 0
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  %1 = tail call i64 @llvm.uadd.sat.i64(i64 %prod.i, i64 %ssub.i)
  %sadd.i = select i1 %ovf.i, i64 -1, i64 %1
  %guard7.i = tail call i64 @rt_tick(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %i4.i, label %parse.0.exit

parse.0.exit:                                     ; preds = %i4.i, %i11.i, %cont.i, %cont6.i
  %common.ret.op.i = phi i64 [ 0, %i11.i ], [ 0, %cont6.i ], [ 0, %cont.i ], [ %r1.0.i, %i4.i ]
  tail call void @rt_leave(ptr %0)
  %cmp = icmp eq i64 %common.ret.op.i, 42
  %cmpw = zext i1 %cmp to i64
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 50, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %parse.0.exit
  %common.ret.op = phi i64 [ %cmpw, %parse.0.exit ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 52, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard5 = tail call i64 @rt_enter(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %i4.i, label %common.ret

i4.i:                                             ; preds = %cont4, %cont6.i
  %r1.0.i = phi i64 [ %sadd.i, %cont6.i ], [ 0, %cont4 ]
  %r3.0.i = phi i64 [ %tail.i, %cont6.i ], [ %cons1, %cont4 ]
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r3.0.i)
  %jz.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.not.i, label %i11.i, label %parse.0.exit

i11.i:                                            ; preds = %i4.i
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r3.0.i)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %parse.0.exit

cont.i:                                           ; preds = %i11.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %r3.0.i)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %cont6.i, label %parse.0.exit

cont6.i:                                          ; preds = %cont.i
  %ssub.i = tail call i64 @llvm.usub.sat.i64(i64 %head.i, i64 48)
  %mulo.i = tail call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r1.0.i, i64 10)
  %prod.i = extractvalue { i64, i1 } %mulo.i, 0
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  %1 = tail call i64 @llvm.uadd.sat.i64(i64 %prod.i, i64 %ssub.i)
  %sadd.i = select i1 %ovf.i, i64 -1, i64 %1
  %guard7.i = tail call i64 @rt_tick(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %i4.i, label %parse.0.exit

parse.0.exit:                                     ; preds = %i4.i, %i11.i, %cont.i, %cont6.i
  %common.ret.op.i = phi i64 [ 0, %i11.i ], [ 0, %cont6.i ], [ 0, %cont.i ], [ %r1.0.i, %i4.i ]
  tail call void @rt_leave(ptr %0)
  %cmp = icmp eq i64 %common.ret.op.i, 42
  %cmpw = zext i1 %cmp to i64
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

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define range(i64 0, 2) i64 @"$main"(ptr %0) local_unnamed_addr #1 {
prologue:
  %cons = tail call i64 @rt_cons(ptr %0, i64 50, i64 0)
  %guard = tail call i64 @rt_faulted(ptr %0)
  %trip.not = icmp eq i64 %guard, 0
  br i1 %trip.not, label %cont, label %common.ret

common.ret:                                       ; preds = %prologue, %cont, %cont4, %parse.0.exit
  %common.ret.op = phi i64 [ %cmpw, %parse.0.exit ], [ 0, %cont4 ], [ 0, %cont ], [ 0, %prologue ]
  ret i64 %common.ret.op

cont:                                             ; preds = %prologue
  %cons1 = tail call i64 @rt_cons(ptr %0, i64 52, i64 %cons)
  %guard2 = tail call i64 @rt_faulted(ptr %0)
  %trip3.not = icmp eq i64 %guard2, 0
  br i1 %trip3.not, label %cont4, label %common.ret

cont4:                                            ; preds = %cont
  %guard5 = tail call i64 @rt_enter(ptr %0)
  %trip6.not = icmp eq i64 %guard5, 0
  br i1 %trip6.not, label %i4.i, label %common.ret

i4.i:                                             ; preds = %cont4, %cont6.i
  %r1.0.i = phi i64 [ %sadd.i, %cont6.i ], [ 0, %cont4 ]
  %r3.0.i = phi i64 [ %tail.i, %cont6.i ], [ %cons1, %cont4 ]
  %isempty.i = tail call i64 @rt_is_empty(ptr %0, i64 %r3.0.i)
  %jz.not.i = icmp eq i64 %isempty.i, 0
  br i1 %jz.not.i, label %i11.i, label %parse.0.exit

i11.i:                                            ; preds = %i4.i
  %head.i = tail call i64 @rt_head(ptr %0, i64 %r3.0.i)
  %guard.i = tail call i64 @rt_faulted(ptr %0)
  %trip.not.i = icmp eq i64 %guard.i, 0
  br i1 %trip.not.i, label %cont.i, label %parse.0.exit

cont.i:                                           ; preds = %i11.i
  %tail.i = tail call i64 @rt_tail(ptr %0, i64 %r3.0.i)
  %guard4.i = tail call i64 @rt_faulted(ptr %0)
  %trip5.not.i = icmp eq i64 %guard4.i, 0
  br i1 %trip5.not.i, label %cont6.i, label %parse.0.exit

cont6.i:                                          ; preds = %cont.i
  %ssub.i = tail call i64 @llvm.usub.sat.i64(i64 %head.i, i64 48)
  %mulo.i = tail call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r1.0.i, i64 10)
  %prod.i = extractvalue { i64, i1 } %mulo.i, 0
  %ovf.i = extractvalue { i64, i1 } %mulo.i, 1
  %1 = tail call i64 @llvm.uadd.sat.i64(i64 %prod.i, i64 %ssub.i)
  %sadd.i = select i1 %ovf.i, i64 -1, i64 %1
  %guard7.i = tail call i64 @rt_tick(ptr %0)
  %trip8.not.i = icmp eq i64 %guard7.i, 0
  br i1 %trip8.not.i, label %i4.i, label %parse.0.exit

parse.0.exit:                                     ; preds = %i4.i, %i11.i, %cont.i, %cont6.i
  %common.ret.op.i = phi i64 [ 0, %i11.i ], [ 0, %cont6.i ], [ 0, %cont.i ], [ %r1.0.i, %i4.i ]
  tail call void @rt_leave(ptr %0)
  %cmp = icmp eq i64 %common.ret.op.i, 42
  %cmpw = zext i1 %cmp to i64
  br label %common.ret
}

attributes #0 = { mustprogress nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
