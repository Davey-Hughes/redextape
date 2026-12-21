;; first-order-05
;; source:
;;   let x = 1; let y = x + x; y * 3
;; ==== built: O0 O1 O2 O3 ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64)

declare i64 @rt_head(ptr, i64)

declare i64 @rt_tail(ptr, i64)

declare i64 @rt_is_empty(ptr, i64)

declare i64 @rt_box(ptr, i64)

declare i64 @rt_box_get(ptr, i64)

declare void @rt_box_set(ptr, i64, i64)

declare i64 @rt_tick(ptr)

declare i64 @rt_enter(ptr)

declare void @rt_leave(ptr)

declare i64 @rt_faulted(ptr)

declare i64 @rt_div(ptr, i64, i64)

declare i64 @rt_mod(ptr, i64, i64)

declare i64 @rt_fail(ptr, i64)

declare i64 @rt_trap(ptr, i64)

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

define i64 @"$main"(ptr %0) {
prologue:
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %r3 = alloca i64, align 8
  store i64 0, ptr %r3, align 8
  %r4 = alloca i64, align 8
  store i64 0, ptr %r4, align 8
  %r5 = alloca i64, align 8
  store i64 0, ptr %r5, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  store i64 1, ptr %r0, align 8
  br label %i1

i1:                                               ; preds = %i0
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r3, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i4:                                               ; preds = %cont
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r4, align 8
  br label %i5

i5:                                               ; preds = %i4
  store i64 3, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %mulo = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %r4.v, i64 %r5.v)
  %res3 = extractvalue { i64, i1 } %mulo, 0
  %ovf4 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf4, label %trap5, label %cont6

i7:                                               ; preds = %cont6
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap5, %trap
  ret i64 0

trap:                                             ; preds = %i3
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i3
  store i64 %res, ptr %r1, align 8
  br label %i4

trap5:                                            ; preds = %i6
  %trap7 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont6:                                            ; preds = %i6
  store i64 %res3, ptr %rr, align 8
  br label %i7
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
;; ==== built: Os ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64)

declare i64 @rt_head(ptr, i64)

declare i64 @rt_tail(ptr, i64)

declare i64 @rt_is_empty(ptr, i64)

declare i64 @rt_box(ptr, i64)

declare i64 @rt_box_get(ptr, i64)

declare void @rt_box_set(ptr, i64, i64)

declare i64 @rt_tick(ptr)

declare i64 @rt_enter(ptr)

declare void @rt_leave(ptr)

declare i64 @rt_faulted(ptr)

declare i64 @rt_div(ptr, i64, i64)

declare i64 @rt_mod(ptr, i64, i64)

declare i64 @rt_fail(ptr, i64)

declare i64 @rt_trap(ptr, i64)

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

; Function Attrs: optsize
define i64 @"$main"(ptr %0) #1 {
prologue:
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %r3 = alloca i64, align 8
  store i64 0, ptr %r3, align 8
  %r4 = alloca i64, align 8
  store i64 0, ptr %r4, align 8
  %r5 = alloca i64, align 8
  store i64 0, ptr %r5, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  store i64 1, ptr %r0, align 8
  br label %i1

i1:                                               ; preds = %i0
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r3, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i4:                                               ; preds = %cont
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r4, align 8
  br label %i5

i5:                                               ; preds = %i4
  store i64 3, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %mulo = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %r4.v, i64 %r5.v)
  %res3 = extractvalue { i64, i1 } %mulo, 0
  %ovf4 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf4, label %trap5, label %cont6

i7:                                               ; preds = %cont6
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap5, %trap
  ret i64 0

trap:                                             ; preds = %i3
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i3
  store i64 %res, ptr %r1, align 8
  br label %i4

trap5:                                            ; preds = %i6
  %trap7 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont6:                                            ; preds = %i6
  store i64 %res3, ptr %rr, align 8
  br label %i7
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { optsize }
;; ==== built: Oz ====
; ModuleID = 'redextape'
source_filename = "redextape"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i64 @rt_cons(ptr, i64, i64)

declare i64 @rt_head(ptr, i64)

declare i64 @rt_tail(ptr, i64)

declare i64 @rt_is_empty(ptr, i64)

declare i64 @rt_box(ptr, i64)

declare i64 @rt_box_get(ptr, i64)

declare void @rt_box_set(ptr, i64, i64)

declare i64 @rt_tick(ptr)

declare i64 @rt_enter(ptr)

declare void @rt_leave(ptr)

declare i64 @rt_faulted(ptr)

declare i64 @rt_div(ptr, i64, i64)

declare i64 @rt_mod(ptr, i64, i64)

declare i64 @rt_fail(ptr, i64)

declare i64 @rt_trap(ptr, i64)

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.uadd.sat.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare i64 @llvm.usub.sat.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64) #0

; Function Attrs: nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64) #0

; Function Attrs: minsize optsize
define i64 @"$main"(ptr %0) #1 {
prologue:
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %r3 = alloca i64, align 8
  store i64 0, ptr %r3, align 8
  %r4 = alloca i64, align 8
  store i64 0, ptr %r4, align 8
  %r5 = alloca i64, align 8
  store i64 0, ptr %r5, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  store i64 1, ptr %r0, align 8
  br label %i1

i1:                                               ; preds = %i0
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r3, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i4:                                               ; preds = %cont
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r4, align 8
  br label %i5

i5:                                               ; preds = %i4
  store i64 3, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %mulo = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %r4.v, i64 %r5.v)
  %res3 = extractvalue { i64, i1 } %mulo, 0
  %ovf4 = extractvalue { i64, i1 } %mulo, 1
  br i1 %ovf4, label %trap5, label %cont6

i7:                                               ; preds = %cont6
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap5, %trap
  ret i64 0

trap:                                             ; preds = %i3
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i3
  store i64 %res, ptr %r1, align 8
  br label %i4

trap5:                                            ; preds = %i6
  %trap7 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont6:                                            ; preds = %i6
  store i64 %res3, ptr %rr, align 8
  br label %i7
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
