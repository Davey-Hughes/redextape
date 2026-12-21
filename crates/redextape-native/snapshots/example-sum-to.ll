;; example-sum-to
;; source:
;;   fn sum_to(n) {
;;       let mut acc = 0;
;;       while n > 0 {
;;           acc = acc + n;
;;           n = n - 1;
;;       }
;;       acc
;;   }
;;
;;   sum_to(5)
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
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i20

i20:                                              ; preds = %i0
  store i64 5, ptr %r0, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i22

i22:                                              ; preds = %i21
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i23:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i22
  ret i64 0

cont:                                             ; preds = %i22
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @sum_to.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i23
}

define private i64 @sum_to.0(ptr %0, i64 %1) {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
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
  %r6 = alloca i64, align 8
  store i64 0, ptr %r6, align 8
  %r7 = alloca i64, align 8
  store i64 0, ptr %r7, align 8
  %r8 = alloca i64, align 8
  store i64 0, ptr %r8, align 8
  %r9 = alloca i64, align 8
  store i64 0, ptr %r9, align 8
  %r10 = alloca i64, align 8
  store i64 0, ptr %r10, align 8
  %r11 = alloca i64, align 8
  store i64 0, ptr %r11, align 8
  %r12 = alloca i64, align 8
  store i64 0, ptr %r12, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  store i64 0, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %cont9, %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i4

i4:                                               ; preds = %i3
  store i64 0, ptr %r5, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp sgt i64 %r4.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i17, label %i7

i7:                                               ; preds = %i6
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r8, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r9, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r8.v, i64 %r9.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i10:                                              ; preds = %cont
  store i64 0, ptr %r7, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r0.v3 = load i64, ptr %r0, align 8
  store i64 %r0.v3, ptr %r11, align 8
  br label %i12

i12:                                              ; preds = %i11
  store i64 1, ptr %r12, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r11.v = load i64, ptr %r11, align 8
  %r12.v = load i64, ptr %r12, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r11.v, i64 %r12.v)
  %res4 = extractvalue { i64, i1 } %subo, 0
  %ovf5 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf5, label %trap6, label %cont7

i14:                                              ; preds = %cont7
  store i64 0, ptr %r10, align 8
  br label %i15

i15:                                              ; preds = %i14
  store i64 0, ptr %r6, align 8
  br label %i16

i16:                                              ; preds = %i15
  %guard = call i64 @rt_tick(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont9

i17:                                              ; preds = %i6
  store i64 0, ptr %r2, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r1.v10 = load i64, ptr %r1, align 8
  store i64 %r1.v10, ptr %rr, align 8
  br label %i19

i19:                                              ; preds = %i18
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i16, %trap6, %trap
  ret i64 0

trap:                                             ; preds = %i9
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i9
  store i64 %res, ptr %r1, align 8
  br label %i10

trap6:                                            ; preds = %i13
  %trap8 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont7:                                            ; preds = %i13
  store i64 %res4, ptr %r0, align 8
  br label %i14

cont9:                                            ; preds = %i16
  br label %i3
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
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i20

i20:                                              ; preds = %i0
  store i64 5, ptr %r0, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i22

i22:                                              ; preds = %i21
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i23:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i22
  ret i64 0

cont:                                             ; preds = %i22
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @sum_to.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i23
}

; Function Attrs: optsize
define private i64 @sum_to.0(ptr %0, i64 %1) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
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
  %r6 = alloca i64, align 8
  store i64 0, ptr %r6, align 8
  %r7 = alloca i64, align 8
  store i64 0, ptr %r7, align 8
  %r8 = alloca i64, align 8
  store i64 0, ptr %r8, align 8
  %r9 = alloca i64, align 8
  store i64 0, ptr %r9, align 8
  %r10 = alloca i64, align 8
  store i64 0, ptr %r10, align 8
  %r11 = alloca i64, align 8
  store i64 0, ptr %r11, align 8
  %r12 = alloca i64, align 8
  store i64 0, ptr %r12, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  store i64 0, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %cont9, %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i4

i4:                                               ; preds = %i3
  store i64 0, ptr %r5, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp sgt i64 %r4.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i17, label %i7

i7:                                               ; preds = %i6
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r8, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r9, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r8.v, i64 %r9.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i10:                                              ; preds = %cont
  store i64 0, ptr %r7, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r0.v3 = load i64, ptr %r0, align 8
  store i64 %r0.v3, ptr %r11, align 8
  br label %i12

i12:                                              ; preds = %i11
  store i64 1, ptr %r12, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r11.v = load i64, ptr %r11, align 8
  %r12.v = load i64, ptr %r12, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r11.v, i64 %r12.v)
  %res4 = extractvalue { i64, i1 } %subo, 0
  %ovf5 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf5, label %trap6, label %cont7

i14:                                              ; preds = %cont7
  store i64 0, ptr %r10, align 8
  br label %i15

i15:                                              ; preds = %i14
  store i64 0, ptr %r6, align 8
  br label %i16

i16:                                              ; preds = %i15
  %guard = call i64 @rt_tick(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont9

i17:                                              ; preds = %i6
  store i64 0, ptr %r2, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r1.v10 = load i64, ptr %r1, align 8
  store i64 %r1.v10, ptr %rr, align 8
  br label %i19

i19:                                              ; preds = %i18
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i16, %trap6, %trap
  ret i64 0

trap:                                             ; preds = %i9
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i9
  store i64 %res, ptr %r1, align 8
  br label %i10

trap6:                                            ; preds = %i13
  %trap8 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont7:                                            ; preds = %i13
  store i64 %res4, ptr %r0, align 8
  br label %i14

cont9:                                            ; preds = %i16
  br label %i3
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
  %r0 = alloca i64, align 8
  store i64 0, ptr %r0, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i20

i20:                                              ; preds = %i0
  store i64 5, ptr %r0, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i22

i22:                                              ; preds = %i21
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i23:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i22
  ret i64 0

cont:                                             ; preds = %i22
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @sum_to.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i23
}

; Function Attrs: minsize optsize
define private i64 @sum_to.0(ptr %0, i64 %1) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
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
  %r6 = alloca i64, align 8
  store i64 0, ptr %r6, align 8
  %r7 = alloca i64, align 8
  store i64 0, ptr %r7, align 8
  %r8 = alloca i64, align 8
  store i64 0, ptr %r8, align 8
  %r9 = alloca i64, align 8
  store i64 0, ptr %r9, align 8
  %r10 = alloca i64, align 8
  store i64 0, ptr %r10, align 8
  %r11 = alloca i64, align 8
  store i64 0, ptr %r11, align 8
  %r12 = alloca i64, align 8
  store i64 0, ptr %r12, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  store i64 0, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %cont9, %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i4

i4:                                               ; preds = %i3
  store i64 0, ptr %r5, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp sgt i64 %r4.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i17, label %i7

i7:                                               ; preds = %i6
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r8, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r9, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r8.v, i64 %r9.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont

i10:                                              ; preds = %cont
  store i64 0, ptr %r7, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r0.v3 = load i64, ptr %r0, align 8
  store i64 %r0.v3, ptr %r11, align 8
  br label %i12

i12:                                              ; preds = %i11
  store i64 1, ptr %r12, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r11.v = load i64, ptr %r11, align 8
  %r12.v = load i64, ptr %r12, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r11.v, i64 %r12.v)
  %res4 = extractvalue { i64, i1 } %subo, 0
  %ovf5 = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf5, label %trap6, label %cont7

i14:                                              ; preds = %cont7
  store i64 0, ptr %r10, align 8
  br label %i15

i15:                                              ; preds = %i14
  store i64 0, ptr %r6, align 8
  br label %i16

i16:                                              ; preds = %i15
  %guard = call i64 @rt_tick(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont9

i17:                                              ; preds = %i6
  store i64 0, ptr %r2, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r1.v10 = load i64, ptr %r1, align 8
  store i64 %r1.v10, ptr %rr, align 8
  br label %i19

i19:                                              ; preds = %i18
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i16, %trap6, %trap
  ret i64 0

trap:                                             ; preds = %i9
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i9
  store i64 %res, ptr %r1, align 8
  br label %i10

trap6:                                            ; preds = %i13
  %trap8 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont7:                                            ; preds = %i13
  store i64 %res4, ptr %r0, align 8
  br label %i14

cont9:                                            ; preds = %i16
  br label %i3
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
