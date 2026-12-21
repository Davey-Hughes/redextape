;; first-order-11
;; source:
;;   fn add1(x) { x + 1 } fn pair_sum(a, b) { a + b } pair_sum(1, add1(2))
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
  %a0 = alloca i64, align 8
  store i64 0, ptr %a0, align 8
  %a1 = alloca i64, align 8
  store i64 0, ptr %a1, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i6

i6:                                               ; preds = %i0
  br label %i13

i13:                                              ; preds = %i6
  store i64 1, ptr %r0, align 8
  br label %i14

i14:                                              ; preds = %i13
  store i64 2, ptr %r2, align 8
  br label %i15

i15:                                              ; preds = %i14
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a0, align 8
  br label %i16

i16:                                              ; preds = %i15
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i17:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r1, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a1, align 8
  br label %i20

i20:                                              ; preds = %i19
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i21:                                              ; preds = %cont3
  %rr.v6 = load i64, ptr %rr, align 8
  ret i64 %rr.v6

exit:                                             ; preds = %i20, %i16
  ret i64 0

cont:                                             ; preds = %i16
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @add1.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i17

cont3:                                            ; preds = %i20
  %a0.v4 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call5 = call i64 @pair_sum.2(ptr %0, i64 %a0.v4, i64 %a1.v)
  store i64 %call5, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i21
}

define private i64 @add1.0(ptr %0, i64 %1) {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %i2
  store i64 1, ptr %r2, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.v, i64 %r2.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i5:                                               ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i4
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i4
  store i64 %res, ptr %rr, align 8
  br label %i5
}

define private i64 @pair_sum.2(ptr %0, i64 %1, i64 %2) {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
  %a1 = alloca i64, align 8
  store i64 %2, ptr %a1, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %r3 = alloca i64, align 8
  store i64 0, ptr %r3, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i7

i7:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i8

i8:                                               ; preds = %i7
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i12:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i11
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i11
  store i64 %res, ptr %rr, align 8
  br label %i12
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
  %a0 = alloca i64, align 8
  store i64 0, ptr %a0, align 8
  %a1 = alloca i64, align 8
  store i64 0, ptr %a1, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i6

i6:                                               ; preds = %i0
  br label %i13

i13:                                              ; preds = %i6
  store i64 1, ptr %r0, align 8
  br label %i14

i14:                                              ; preds = %i13
  store i64 2, ptr %r2, align 8
  br label %i15

i15:                                              ; preds = %i14
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a0, align 8
  br label %i16

i16:                                              ; preds = %i15
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i17:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r1, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a1, align 8
  br label %i20

i20:                                              ; preds = %i19
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i21:                                              ; preds = %cont3
  %rr.v6 = load i64, ptr %rr, align 8
  ret i64 %rr.v6

exit:                                             ; preds = %i20, %i16
  ret i64 0

cont:                                             ; preds = %i16
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @add1.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i17

cont3:                                            ; preds = %i20
  %a0.v4 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call5 = call i64 @pair_sum.2(ptr %0, i64 %a0.v4, i64 %a1.v)
  store i64 %call5, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i21
}

; Function Attrs: optsize
define private i64 @add1.0(ptr %0, i64 %1) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %i2
  store i64 1, ptr %r2, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.v, i64 %r2.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i5:                                               ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i4
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i4
  store i64 %res, ptr %rr, align 8
  br label %i5
}

; Function Attrs: optsize
define private i64 @pair_sum.2(ptr %0, i64 %1, i64 %2) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
  %a1 = alloca i64, align 8
  store i64 %2, ptr %a1, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %r3 = alloca i64, align 8
  store i64 0, ptr %r3, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i7

i7:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i8

i8:                                               ; preds = %i7
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i12:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i11
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i11
  store i64 %res, ptr %rr, align 8
  br label %i12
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
  %a0 = alloca i64, align 8
  store i64 0, ptr %a0, align 8
  %a1 = alloca i64, align 8
  store i64 0, ptr %a1, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i6

i6:                                               ; preds = %i0
  br label %i13

i13:                                              ; preds = %i6
  store i64 1, ptr %r0, align 8
  br label %i14

i14:                                              ; preds = %i13
  store i64 2, ptr %r2, align 8
  br label %i15

i15:                                              ; preds = %i14
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a0, align 8
  br label %i16

i16:                                              ; preds = %i15
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i17:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r1, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a1, align 8
  br label %i20

i20:                                              ; preds = %i19
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i21:                                              ; preds = %cont3
  %rr.v6 = load i64, ptr %rr, align 8
  ret i64 %rr.v6

exit:                                             ; preds = %i20, %i16
  ret i64 0

cont:                                             ; preds = %i16
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @add1.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i17

cont3:                                            ; preds = %i20
  %a0.v4 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call5 = call i64 @pair_sum.2(ptr %0, i64 %a0.v4, i64 %a1.v)
  store i64 %call5, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i21
}

; Function Attrs: minsize optsize
define private i64 @add1.0(ptr %0, i64 %1) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %i2
  store i64 1, ptr %r2, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r1.v, i64 %r2.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i5:                                               ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i4
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i4
  store i64 %res, ptr %rr, align 8
  br label %i5
}

; Function Attrs: minsize optsize
define private i64 @pair_sum.2(ptr %0, i64 %1, i64 %2) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
  %a1 = alloca i64, align 8
  store i64 %2, ptr %a1, align 8
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %r1 = alloca i64, align 8
  store i64 0, ptr %r1, align 8
  %r2 = alloca i64, align 8
  store i64 0, ptr %r2, align 8
  %r3 = alloca i64, align 8
  store i64 0, ptr %r3, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i7

i7:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i8

i8:                                               ; preds = %i7
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i12:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i11
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i11
  store i64 %res, ptr %rr, align 8
  br label %i12
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
