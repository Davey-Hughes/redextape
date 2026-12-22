;; example-signed
;; source:
;;   fn delta(a: Int, b: Int) -> Int {
;;       b - a
;;   }
;;
;;   let steps = [delta(5, 2), delta(1, -3), delta(-4, -2)];
;;   steps.sum()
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
  %r13 = alloca i64, align 8
  store i64 0, ptr %r13, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i16

i16:                                              ; preds = %i0
  br label %i23

i23:                                              ; preds = %i16
  store i64 5, ptr %r2, align 8
  br label %i24

i24:                                              ; preds = %i23
  store i64 2, ptr %r3, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a0, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %a1, align 8
  br label %i27

i27:                                              ; preds = %i26
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i28:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r1, align 8
  br label %i29

i29:                                              ; preds = %i28
  store i64 1, ptr %r6, align 8
  br label %i30

i30:                                              ; preds = %i29
  store i64 -3, ptr %r7, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %a1, align 8
  br label %i33

i33:                                              ; preds = %i32
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i34:                                              ; preds = %cont3
  %rr.v7 = load i64, ptr %rr, align 8
  store i64 %rr.v7, ptr %r5, align 8
  br label %i35

i35:                                              ; preds = %i34
  store i64 -4, ptr %r10, align 8
  br label %i36

i36:                                              ; preds = %i35
  store i64 -2, ptr %r11, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a0, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a1, align 8
  br label %i39

i39:                                              ; preds = %i38
  %guard8 = call i64 @rt_enter(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i40:                                              ; preds = %cont10
  %rr.v14 = load i64, ptr %rr, align 8
  store i64 %rr.v14, ptr %r9, align 8
  br label %i41

i41:                                              ; preds = %i40
  store i64 0, ptr %r12, align 8
  br label %i42

i42:                                              ; preds = %i41
  %r9.v = load i64, ptr %r9, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r12.v)
  store i64 %cons, ptr %r8, align 8
  %guard15 = call i64 @rt_faulted(ptr %0)
  %trip16 = icmp ne i64 %guard15, 0
  br i1 %trip16, label %exit, label %cont17

i43:                                              ; preds = %cont17
  %r5.v = load i64, ptr %r5, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons18 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r8.v)
  store i64 %cons18, ptr %r4, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i44:                                              ; preds = %cont21
  %r1.v = load i64, ptr %r1, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons22 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r4.v)
  store i64 %cons22, ptr %r0, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i45:                                              ; preds = %cont25
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r13, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %a0, align 8
  br label %i47

i47:                                              ; preds = %i46
  %guard26 = call i64 @rt_enter(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i48:                                              ; preds = %cont28
  %rr.v31 = load i64, ptr %rr, align 8
  ret i64 %rr.v31

exit:                                             ; preds = %i47, %i44, %i43, %i42, %i39, %i33, %i27
  ret i64 0

cont:                                             ; preds = %i27
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @delta.4(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i28

cont3:                                            ; preds = %i33
  %a0.v4 = load i64, ptr %a0, align 8
  %a1.v5 = load i64, ptr %a1, align 8
  %call6 = call i64 @delta.4(ptr %0, i64 %a0.v4, i64 %a1.v5)
  store i64 %call6, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i34

cont10:                                           ; preds = %i39
  %a0.v11 = load i64, ptr %a0, align 8
  %a1.v12 = load i64, ptr %a1, align 8
  %call13 = call i64 @delta.4(ptr %0, i64 %a0.v11, i64 %a1.v12)
  store i64 %call13, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i40

cont17:                                           ; preds = %i42
  br label %i43

cont21:                                           ; preds = %i43
  br label %i44

cont25:                                           ; preds = %i44
  br label %i45

cont28:                                           ; preds = %i47
  %a0.v29 = load i64, ptr %a0, align 8
  %call30 = call i64 @"$list_int_sum.0"(ptr %0, i64 %a0.v29)
  store i64 %call30, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i48
}

define private i64 @"$list_int_sum.0"(ptr %0, i64 %1) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r2.v = load i64, ptr %r2, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r2.v)
  store i64 %isempty, ptr %r1, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  %jz = icmp eq i64 %r1.v, 0
  br i1 %jz, label %i7, label %i5

i5:                                               ; preds = %i4
  store i64 0, ptr %rr, align 8
  br label %i6

i6:                                               ; preds = %i5
  br label %i15

i7:                                               ; preds = %i4
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r4, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i9:                                               ; preds = %cont
  %r0.v2 = load i64, ptr %r0, align 8
  store i64 %r0.v2, ptr %r7, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i11:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i12

i12:                                              ; preds = %i11
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i13:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r5, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r3.v, i64 %r5.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

i15:                                              ; preds = %cont10, %i6
  %rr.v12 = load i64, ptr %rr, align 8
  ret i64 %rr.v12

exit:                                             ; preds = %trap, %i12, %i10, %i8
  ret i64 0

cont:                                             ; preds = %i8
  br label %i9

cont5:                                            ; preds = %i10
  br label %i11

cont8:                                            ; preds = %i12
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_int_sum.0"(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i13

trap:                                             ; preds = %i14
  %trap11 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont10:                                           ; preds = %i14
  store i64 %res, ptr %rr, align 8
  br label %i15
}

define private i64 @delta.4(ptr %0, i64 %1, i64 %2) {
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
  br label %i17

i17:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i18

i18:                                              ; preds = %i17
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r2, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

i22:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i21
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i21
  store i64 %res, ptr %rr, align 8
  br label %i22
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
  %r13 = alloca i64, align 8
  store i64 0, ptr %r13, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i16

i16:                                              ; preds = %i0
  br label %i23

i23:                                              ; preds = %i16
  store i64 5, ptr %r2, align 8
  br label %i24

i24:                                              ; preds = %i23
  store i64 2, ptr %r3, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a0, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %a1, align 8
  br label %i27

i27:                                              ; preds = %i26
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i28:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r1, align 8
  br label %i29

i29:                                              ; preds = %i28
  store i64 1, ptr %r6, align 8
  br label %i30

i30:                                              ; preds = %i29
  store i64 -3, ptr %r7, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %a1, align 8
  br label %i33

i33:                                              ; preds = %i32
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i34:                                              ; preds = %cont3
  %rr.v7 = load i64, ptr %rr, align 8
  store i64 %rr.v7, ptr %r5, align 8
  br label %i35

i35:                                              ; preds = %i34
  store i64 -4, ptr %r10, align 8
  br label %i36

i36:                                              ; preds = %i35
  store i64 -2, ptr %r11, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a0, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a1, align 8
  br label %i39

i39:                                              ; preds = %i38
  %guard8 = call i64 @rt_enter(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i40:                                              ; preds = %cont10
  %rr.v14 = load i64, ptr %rr, align 8
  store i64 %rr.v14, ptr %r9, align 8
  br label %i41

i41:                                              ; preds = %i40
  store i64 0, ptr %r12, align 8
  br label %i42

i42:                                              ; preds = %i41
  %r9.v = load i64, ptr %r9, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r12.v)
  store i64 %cons, ptr %r8, align 8
  %guard15 = call i64 @rt_faulted(ptr %0)
  %trip16 = icmp ne i64 %guard15, 0
  br i1 %trip16, label %exit, label %cont17

i43:                                              ; preds = %cont17
  %r5.v = load i64, ptr %r5, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons18 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r8.v)
  store i64 %cons18, ptr %r4, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i44:                                              ; preds = %cont21
  %r1.v = load i64, ptr %r1, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons22 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r4.v)
  store i64 %cons22, ptr %r0, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i45:                                              ; preds = %cont25
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r13, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %a0, align 8
  br label %i47

i47:                                              ; preds = %i46
  %guard26 = call i64 @rt_enter(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i48:                                              ; preds = %cont28
  %rr.v31 = load i64, ptr %rr, align 8
  ret i64 %rr.v31

exit:                                             ; preds = %i47, %i44, %i43, %i42, %i39, %i33, %i27
  ret i64 0

cont:                                             ; preds = %i27
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @delta.4(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i28

cont3:                                            ; preds = %i33
  %a0.v4 = load i64, ptr %a0, align 8
  %a1.v5 = load i64, ptr %a1, align 8
  %call6 = call i64 @delta.4(ptr %0, i64 %a0.v4, i64 %a1.v5)
  store i64 %call6, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i34

cont10:                                           ; preds = %i39
  %a0.v11 = load i64, ptr %a0, align 8
  %a1.v12 = load i64, ptr %a1, align 8
  %call13 = call i64 @delta.4(ptr %0, i64 %a0.v11, i64 %a1.v12)
  store i64 %call13, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i40

cont17:                                           ; preds = %i42
  br label %i43

cont21:                                           ; preds = %i43
  br label %i44

cont25:                                           ; preds = %i44
  br label %i45

cont28:                                           ; preds = %i47
  %a0.v29 = load i64, ptr %a0, align 8
  %call30 = call i64 @"$list_int_sum.0"(ptr %0, i64 %a0.v29)
  store i64 %call30, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i48
}

; Function Attrs: optsize
define private i64 @"$list_int_sum.0"(ptr %0, i64 %1) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r2.v = load i64, ptr %r2, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r2.v)
  store i64 %isempty, ptr %r1, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  %jz = icmp eq i64 %r1.v, 0
  br i1 %jz, label %i7, label %i5

i5:                                               ; preds = %i4
  store i64 0, ptr %rr, align 8
  br label %i6

i6:                                               ; preds = %i5
  br label %i15

i7:                                               ; preds = %i4
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r4, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i9:                                               ; preds = %cont
  %r0.v2 = load i64, ptr %r0, align 8
  store i64 %r0.v2, ptr %r7, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i11:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i12

i12:                                              ; preds = %i11
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i13:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r5, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r3.v, i64 %r5.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

i15:                                              ; preds = %cont10, %i6
  %rr.v12 = load i64, ptr %rr, align 8
  ret i64 %rr.v12

exit:                                             ; preds = %trap, %i12, %i10, %i8
  ret i64 0

cont:                                             ; preds = %i8
  br label %i9

cont5:                                            ; preds = %i10
  br label %i11

cont8:                                            ; preds = %i12
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_int_sum.0"(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i13

trap:                                             ; preds = %i14
  %trap11 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont10:                                           ; preds = %i14
  store i64 %res, ptr %rr, align 8
  br label %i15
}

; Function Attrs: optsize
define private i64 @delta.4(ptr %0, i64 %1, i64 %2) #1 {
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
  br label %i17

i17:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i18

i18:                                              ; preds = %i17
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r2, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

i22:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i21
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i21
  store i64 %res, ptr %rr, align 8
  br label %i22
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
  %r13 = alloca i64, align 8
  store i64 0, ptr %r13, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i16

i16:                                              ; preds = %i0
  br label %i23

i23:                                              ; preds = %i16
  store i64 5, ptr %r2, align 8
  br label %i24

i24:                                              ; preds = %i23
  store i64 2, ptr %r3, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a0, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %a1, align 8
  br label %i27

i27:                                              ; preds = %i26
  %guard = call i64 @rt_enter(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i28:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r1, align 8
  br label %i29

i29:                                              ; preds = %i28
  store i64 1, ptr %r6, align 8
  br label %i30

i30:                                              ; preds = %i29
  store i64 -3, ptr %r7, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %a1, align 8
  br label %i33

i33:                                              ; preds = %i32
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i34:                                              ; preds = %cont3
  %rr.v7 = load i64, ptr %rr, align 8
  store i64 %rr.v7, ptr %r5, align 8
  br label %i35

i35:                                              ; preds = %i34
  store i64 -4, ptr %r10, align 8
  br label %i36

i36:                                              ; preds = %i35
  store i64 -2, ptr %r11, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a0, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a1, align 8
  br label %i39

i39:                                              ; preds = %i38
  %guard8 = call i64 @rt_enter(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i40:                                              ; preds = %cont10
  %rr.v14 = load i64, ptr %rr, align 8
  store i64 %rr.v14, ptr %r9, align 8
  br label %i41

i41:                                              ; preds = %i40
  store i64 0, ptr %r12, align 8
  br label %i42

i42:                                              ; preds = %i41
  %r9.v = load i64, ptr %r9, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r12.v)
  store i64 %cons, ptr %r8, align 8
  %guard15 = call i64 @rt_faulted(ptr %0)
  %trip16 = icmp ne i64 %guard15, 0
  br i1 %trip16, label %exit, label %cont17

i43:                                              ; preds = %cont17
  %r5.v = load i64, ptr %r5, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons18 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r8.v)
  store i64 %cons18, ptr %r4, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i44:                                              ; preds = %cont21
  %r1.v = load i64, ptr %r1, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons22 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r4.v)
  store i64 %cons22, ptr %r0, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i45:                                              ; preds = %cont25
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r13, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %a0, align 8
  br label %i47

i47:                                              ; preds = %i46
  %guard26 = call i64 @rt_enter(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i48:                                              ; preds = %cont28
  %rr.v31 = load i64, ptr %rr, align 8
  ret i64 %rr.v31

exit:                                             ; preds = %i47, %i44, %i43, %i42, %i39, %i33, %i27
  ret i64 0

cont:                                             ; preds = %i27
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @delta.4(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i28

cont3:                                            ; preds = %i33
  %a0.v4 = load i64, ptr %a0, align 8
  %a1.v5 = load i64, ptr %a1, align 8
  %call6 = call i64 @delta.4(ptr %0, i64 %a0.v4, i64 %a1.v5)
  store i64 %call6, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i34

cont10:                                           ; preds = %i39
  %a0.v11 = load i64, ptr %a0, align 8
  %a1.v12 = load i64, ptr %a1, align 8
  %call13 = call i64 @delta.4(ptr %0, i64 %a0.v11, i64 %a1.v12)
  store i64 %call13, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i40

cont17:                                           ; preds = %i42
  br label %i43

cont21:                                           ; preds = %i43
  br label %i44

cont25:                                           ; preds = %i44
  br label %i45

cont28:                                           ; preds = %i47
  %a0.v29 = load i64, ptr %a0, align 8
  %call30 = call i64 @"$list_int_sum.0"(ptr %0, i64 %a0.v29)
  store i64 %call30, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i48
}

; Function Attrs: minsize optsize
define private i64 @"$list_int_sum.0"(ptr %0, i64 %1) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r2.v = load i64, ptr %r2, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r2.v)
  store i64 %isempty, ptr %r1, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  %jz = icmp eq i64 %r1.v, 0
  br i1 %jz, label %i7, label %i5

i5:                                               ; preds = %i4
  store i64 0, ptr %rr, align 8
  br label %i6

i6:                                               ; preds = %i5
  br label %i15

i7:                                               ; preds = %i4
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r4, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i9:                                               ; preds = %cont
  %r0.v2 = load i64, ptr %r0, align 8
  store i64 %r0.v2, ptr %r7, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i11:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i12

i12:                                              ; preds = %i11
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i13:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r5, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r3.v, i64 %r5.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont10

i15:                                              ; preds = %cont10, %i6
  %rr.v12 = load i64, ptr %rr, align 8
  ret i64 %rr.v12

exit:                                             ; preds = %trap, %i12, %i10, %i8
  ret i64 0

cont:                                             ; preds = %i8
  br label %i9

cont5:                                            ; preds = %i10
  br label %i11

cont8:                                            ; preds = %i12
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_int_sum.0"(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i13

trap:                                             ; preds = %i14
  %trap11 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont10:                                           ; preds = %i14
  store i64 %res, ptr %rr, align 8
  br label %i15
}

; Function Attrs: minsize optsize
define private i64 @delta.4(ptr %0, i64 %1, i64 %2) #1 {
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
  br label %i17

i17:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i18

i18:                                              ; preds = %i17
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r2, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r2.v, i64 %r3.v)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont

i22:                                              ; preds = %cont
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %trap
  ret i64 0

trap:                                             ; preds = %i21
  %trap1 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont:                                             ; preds = %i21
  store i64 %res, ptr %rr, align 8
  br label %i22
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
