;; example-count-passing
;; source:
;;   let passes = |score| score >= 5;
;;   [3, 7, 5, 2].filter(passes).len()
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
  br label %i15

i15:                                              ; preds = %i0
  br label %i31

i31:                                              ; preds = %i15
  br label %i65

i65:                                              ; preds = %i31
  store i64 0, ptr %r1, align 8
  br label %i66

i66:                                              ; preds = %i65
  store i64 0, ptr %r2, align 8
  br label %i67

i67:                                              ; preds = %i66
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r2.v)
  store i64 %cons, ptr %r0, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i68:                                              ; preds = %cont
  store i64 3, ptr %r6, align 8
  br label %i69

i69:                                              ; preds = %i68
  store i64 7, ptr %r8, align 8
  br label %i70

i70:                                              ; preds = %i69
  store i64 5, ptr %r10, align 8
  br label %i71

i71:                                              ; preds = %i70
  store i64 2, ptr %r12, align 8
  br label %i72

i72:                                              ; preds = %i71
  store i64 0, ptr %r13, align 8
  br label %i73

i73:                                              ; preds = %i72
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons1, ptr %r11, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i74:                                              ; preds = %cont4
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons5, ptr %r9, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i75:                                              ; preds = %cont8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons9, ptr %r7, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i76:                                              ; preds = %cont12
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons13, ptr %r4, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i77:                                              ; preds = %cont16
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r5, align 8
  br label %i78

i78:                                              ; preds = %i77
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %a0, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a1, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard17 = call i64 @rt_enter(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i81:                                              ; preds = %cont19
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r3, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %a0, align 8
  br label %i83

i83:                                              ; preds = %i82
  %guard20 = call i64 @rt_enter(ptr %0)
  %trip21 = icmp ne i64 %guard20, 0
  br i1 %trip21, label %exit, label %cont22

i84:                                              ; preds = %cont22
  %rr.v25 = load i64, ptr %rr, align 8
  ret i64 %rr.v25

exit:                                             ; preds = %i83, %i80, %i76, %i75, %i74, %i73, %i67
  ret i64 0

cont:                                             ; preds = %i67
  br label %i68

cont4:                                            ; preds = %i73
  br label %i74

cont8:                                            ; preds = %i74
  br label %i75

cont12:                                           ; preds = %i75
  br label %i76

cont16:                                           ; preds = %i76
  br label %i77

cont19:                                           ; preds = %i80
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i81

cont22:                                           ; preds = %i83
  %a0.v23 = load i64, ptr %a0, align 8
  %call24 = call i64 @"$list_len.0"(ptr %0, i64 %a0.v23)
  store i64 %call24, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i84
}

define private i64 @"$list_len.0"(ptr %0, i64 %1) {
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
  br label %i14

i7:                                               ; preds = %i4
  store i64 1, ptr %r3, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r6, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r6.v = load i64, ptr %r6, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r6.v)
  store i64 %tail, ptr %r5, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i10:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i11

i11:                                              ; preds = %i10
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r3.v, i64 %r4.v)
  store i64 %sadd, ptr %rr, align 8
  br label %i14

i14:                                              ; preds = %i13, %i6
  %rr.v6 = load i64, ptr %rr, align 8
  ret i64 %rr.v6

exit:                                             ; preds = %i11, %i9
  ret i64 0

cont:                                             ; preds = %i9
  br label %i10

cont4:                                            ; preds = %i11
  %a0.v5 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_len.0"(ptr %0, i64 %a0.v5)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i12
}

define private i64 @"$apply1.4"(ptr %0, i64 %1, i64 %2) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i16

i16:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i17

i17:                                              ; preds = %i16
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i20:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i28, label %i23

i23:                                              ; preds = %i22
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i25

i25:                                              ; preds = %i24
  store i64 5, ptr %r8, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cmp1 = icmp uge i64 %r7.v, %r8.v
  %cmpw2 = zext i1 %cmp1 to i64
  store i64 %cmpw2, ptr %rr, align 8
  br label %i27

i27:                                              ; preds = %i26
  br label %i30

i28:                                              ; preds = %i22
  store i64 0, ptr %r9, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r9.v = load i64, ptr %r9, align 8
  %head3 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head3, ptr %rr, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i30:                                              ; preds = %cont6, %i27
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i29, %i19
  ret i64 0

cont:                                             ; preds = %i19
  br label %i20

cont6:                                            ; preds = %i29
  br label %i30
}

define private i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) {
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
  %r14 = alloca i64, align 8
  store i64 0, ptr %r14, align 8
  %r15 = alloca i64, align 8
  store i64 0, ptr %r15, align 8
  %r16 = alloca i64, align 8
  store i64 0, ptr %r16, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i32

i32:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i33

i33:                                              ; preds = %i32
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i39, label %i37

i37:                                              ; preds = %i36
  store i64 0, ptr %rr, align 8
  br label %i38

i38:                                              ; preds = %i37
  br label %i64

i39:                                              ; preds = %i36
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i40

i40:                                              ; preds = %i39
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i42:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i44

i44:                                              ; preds = %i43
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i45:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r4.v = load i64, ptr %r4, align 8
  %jz7 = icmp eq i64 %r4.v, 0
  br i1 %jz7, label %i58, label %i47

i47:                                              ; preds = %i46
  %r0.v8 = load i64, ptr %r0, align 8
  store i64 %r0.v8, ptr %r9, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r9.v = load i64, ptr %r9, align 8
  %head9 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head9, ptr %r8, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i49:                                              ; preds = %cont12
  %r0.v13 = load i64, ptr %r0, align 8
  store i64 %r0.v13, ptr %r13, align 8
  br label %i50

i50:                                              ; preds = %i49
  %r13.v = load i64, ptr %r13, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r13.v)
  store i64 %tail, ptr %r11, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i51:                                              ; preds = %cont16
  %r1.v17 = load i64, ptr %r1, align 8
  store i64 %r1.v17, ptr %r12, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a0, align 8
  br label %i53

i53:                                              ; preds = %i52
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %a1, align 8
  br label %i54

i54:                                              ; preds = %i53
  %guard18 = call i64 @rt_enter(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i55:                                              ; preds = %cont20
  %rr.v24 = load i64, ptr %rr, align 8
  store i64 %rr.v24, ptr %r10, align 8
  br label %i56

i56:                                              ; preds = %i55
  %r8.v = load i64, ptr %r8, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r10.v)
  store i64 %cons, ptr %rr, align 8
  %guard25 = call i64 @rt_faulted(ptr %0)
  %trip26 = icmp ne i64 %guard25, 0
  br i1 %trip26, label %exit, label %cont27

i57:                                              ; preds = %cont27
  br label %i64

i58:                                              ; preds = %i46
  %r0.v28 = load i64, ptr %r0, align 8
  store i64 %r0.v28, ptr %r16, align 8
  br label %i59

i59:                                              ; preds = %i58
  %r16.v = load i64, ptr %r16, align 8
  %tail29 = call i64 @rt_tail(ptr %0, i64 %r16.v)
  store i64 %tail29, ptr %r14, align 8
  %guard30 = call i64 @rt_faulted(ptr %0)
  %trip31 = icmp ne i64 %guard30, 0
  br i1 %trip31, label %exit, label %cont32

i60:                                              ; preds = %cont32
  %r1.v33 = load i64, ptr %r1, align 8
  store i64 %r1.v33, ptr %r15, align 8
  br label %i61

i61:                                              ; preds = %i60
  %r14.v = load i64, ptr %r14, align 8
  store i64 %r14.v, ptr %a0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %a1, align 8
  br label %i63

i63:                                              ; preds = %i62
  %guard34 = call i64 @rt_enter(ptr %0)
  %trip35 = icmp ne i64 %guard34, 0
  br i1 %trip35, label %exit, label %cont36

i64:                                              ; preds = %cont36, %i57, %i38
  %rr.v40 = load i64, ptr %rr, align 8
  ret i64 %rr.v40

exit:                                             ; preds = %i63, %i59, %i56, %i54, %i50, %i48, %i44, %i41
  ret i64 0

cont:                                             ; preds = %i41
  br label %i42

cont4:                                            ; preds = %i44
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.4"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i45

cont12:                                           ; preds = %i48
  br label %i49

cont16:                                           ; preds = %i50
  br label %i51

cont20:                                           ; preds = %i54
  %a0.v21 = load i64, ptr %a0, align 8
  %a1.v22 = load i64, ptr %a1, align 8
  %call23 = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v21, i64 %a1.v22)
  store i64 %call23, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i55

cont27:                                           ; preds = %i56
  br label %i57

cont32:                                           ; preds = %i59
  br label %i60

cont36:                                           ; preds = %i63
  %a0.v37 = load i64, ptr %a0, align 8
  %a1.v38 = load i64, ptr %a1, align 8
  %call39 = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v37, i64 %a1.v38)
  store i64 %call39, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i64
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
  br label %i15

i15:                                              ; preds = %i0
  br label %i31

i31:                                              ; preds = %i15
  br label %i65

i65:                                              ; preds = %i31
  store i64 0, ptr %r1, align 8
  br label %i66

i66:                                              ; preds = %i65
  store i64 0, ptr %r2, align 8
  br label %i67

i67:                                              ; preds = %i66
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r2.v)
  store i64 %cons, ptr %r0, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i68:                                              ; preds = %cont
  store i64 3, ptr %r6, align 8
  br label %i69

i69:                                              ; preds = %i68
  store i64 7, ptr %r8, align 8
  br label %i70

i70:                                              ; preds = %i69
  store i64 5, ptr %r10, align 8
  br label %i71

i71:                                              ; preds = %i70
  store i64 2, ptr %r12, align 8
  br label %i72

i72:                                              ; preds = %i71
  store i64 0, ptr %r13, align 8
  br label %i73

i73:                                              ; preds = %i72
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons1, ptr %r11, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i74:                                              ; preds = %cont4
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons5, ptr %r9, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i75:                                              ; preds = %cont8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons9, ptr %r7, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i76:                                              ; preds = %cont12
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons13, ptr %r4, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i77:                                              ; preds = %cont16
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r5, align 8
  br label %i78

i78:                                              ; preds = %i77
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %a0, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a1, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard17 = call i64 @rt_enter(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i81:                                              ; preds = %cont19
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r3, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %a0, align 8
  br label %i83

i83:                                              ; preds = %i82
  %guard20 = call i64 @rt_enter(ptr %0)
  %trip21 = icmp ne i64 %guard20, 0
  br i1 %trip21, label %exit, label %cont22

i84:                                              ; preds = %cont22
  %rr.v25 = load i64, ptr %rr, align 8
  ret i64 %rr.v25

exit:                                             ; preds = %i83, %i80, %i76, %i75, %i74, %i73, %i67
  ret i64 0

cont:                                             ; preds = %i67
  br label %i68

cont4:                                            ; preds = %i73
  br label %i74

cont8:                                            ; preds = %i74
  br label %i75

cont12:                                           ; preds = %i75
  br label %i76

cont16:                                           ; preds = %i76
  br label %i77

cont19:                                           ; preds = %i80
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i81

cont22:                                           ; preds = %i83
  %a0.v23 = load i64, ptr %a0, align 8
  %call24 = call i64 @"$list_len.0"(ptr %0, i64 %a0.v23)
  store i64 %call24, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i84
}

; Function Attrs: optsize
define private i64 @"$list_len.0"(ptr %0, i64 %1) #1 {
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
  br label %i14

i7:                                               ; preds = %i4
  store i64 1, ptr %r3, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r6, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r6.v = load i64, ptr %r6, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r6.v)
  store i64 %tail, ptr %r5, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i10:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i11

i11:                                              ; preds = %i10
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r3.v, i64 %r4.v)
  store i64 %sadd, ptr %rr, align 8
  br label %i14

i14:                                              ; preds = %i13, %i6
  %rr.v6 = load i64, ptr %rr, align 8
  ret i64 %rr.v6

exit:                                             ; preds = %i11, %i9
  ret i64 0

cont:                                             ; preds = %i9
  br label %i10

cont4:                                            ; preds = %i11
  %a0.v5 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_len.0"(ptr %0, i64 %a0.v5)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i12
}

; Function Attrs: optsize
define private i64 @"$apply1.4"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i16

i16:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i17

i17:                                              ; preds = %i16
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i20:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i28, label %i23

i23:                                              ; preds = %i22
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i25

i25:                                              ; preds = %i24
  store i64 5, ptr %r8, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cmp1 = icmp uge i64 %r7.v, %r8.v
  %cmpw2 = zext i1 %cmp1 to i64
  store i64 %cmpw2, ptr %rr, align 8
  br label %i27

i27:                                              ; preds = %i26
  br label %i30

i28:                                              ; preds = %i22
  store i64 0, ptr %r9, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r9.v = load i64, ptr %r9, align 8
  %head3 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head3, ptr %rr, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i30:                                              ; preds = %cont6, %i27
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i29, %i19
  ret i64 0

cont:                                             ; preds = %i19
  br label %i20

cont6:                                            ; preds = %i29
  br label %i30
}

; Function Attrs: optsize
define private i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) #1 {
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
  %r14 = alloca i64, align 8
  store i64 0, ptr %r14, align 8
  %r15 = alloca i64, align 8
  store i64 0, ptr %r15, align 8
  %r16 = alloca i64, align 8
  store i64 0, ptr %r16, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i32

i32:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i33

i33:                                              ; preds = %i32
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i39, label %i37

i37:                                              ; preds = %i36
  store i64 0, ptr %rr, align 8
  br label %i38

i38:                                              ; preds = %i37
  br label %i64

i39:                                              ; preds = %i36
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i40

i40:                                              ; preds = %i39
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i42:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i44

i44:                                              ; preds = %i43
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i45:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r4.v = load i64, ptr %r4, align 8
  %jz7 = icmp eq i64 %r4.v, 0
  br i1 %jz7, label %i58, label %i47

i47:                                              ; preds = %i46
  %r0.v8 = load i64, ptr %r0, align 8
  store i64 %r0.v8, ptr %r9, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r9.v = load i64, ptr %r9, align 8
  %head9 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head9, ptr %r8, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i49:                                              ; preds = %cont12
  %r0.v13 = load i64, ptr %r0, align 8
  store i64 %r0.v13, ptr %r13, align 8
  br label %i50

i50:                                              ; preds = %i49
  %r13.v = load i64, ptr %r13, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r13.v)
  store i64 %tail, ptr %r11, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i51:                                              ; preds = %cont16
  %r1.v17 = load i64, ptr %r1, align 8
  store i64 %r1.v17, ptr %r12, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a0, align 8
  br label %i53

i53:                                              ; preds = %i52
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %a1, align 8
  br label %i54

i54:                                              ; preds = %i53
  %guard18 = call i64 @rt_enter(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i55:                                              ; preds = %cont20
  %rr.v24 = load i64, ptr %rr, align 8
  store i64 %rr.v24, ptr %r10, align 8
  br label %i56

i56:                                              ; preds = %i55
  %r8.v = load i64, ptr %r8, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r10.v)
  store i64 %cons, ptr %rr, align 8
  %guard25 = call i64 @rt_faulted(ptr %0)
  %trip26 = icmp ne i64 %guard25, 0
  br i1 %trip26, label %exit, label %cont27

i57:                                              ; preds = %cont27
  br label %i64

i58:                                              ; preds = %i46
  %r0.v28 = load i64, ptr %r0, align 8
  store i64 %r0.v28, ptr %r16, align 8
  br label %i59

i59:                                              ; preds = %i58
  %r16.v = load i64, ptr %r16, align 8
  %tail29 = call i64 @rt_tail(ptr %0, i64 %r16.v)
  store i64 %tail29, ptr %r14, align 8
  %guard30 = call i64 @rt_faulted(ptr %0)
  %trip31 = icmp ne i64 %guard30, 0
  br i1 %trip31, label %exit, label %cont32

i60:                                              ; preds = %cont32
  %r1.v33 = load i64, ptr %r1, align 8
  store i64 %r1.v33, ptr %r15, align 8
  br label %i61

i61:                                              ; preds = %i60
  %r14.v = load i64, ptr %r14, align 8
  store i64 %r14.v, ptr %a0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %a1, align 8
  br label %i63

i63:                                              ; preds = %i62
  %guard34 = call i64 @rt_enter(ptr %0)
  %trip35 = icmp ne i64 %guard34, 0
  br i1 %trip35, label %exit, label %cont36

i64:                                              ; preds = %cont36, %i57, %i38
  %rr.v40 = load i64, ptr %rr, align 8
  ret i64 %rr.v40

exit:                                             ; preds = %i63, %i59, %i56, %i54, %i50, %i48, %i44, %i41
  ret i64 0

cont:                                             ; preds = %i41
  br label %i42

cont4:                                            ; preds = %i44
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.4"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i45

cont12:                                           ; preds = %i48
  br label %i49

cont16:                                           ; preds = %i50
  br label %i51

cont20:                                           ; preds = %i54
  %a0.v21 = load i64, ptr %a0, align 8
  %a1.v22 = load i64, ptr %a1, align 8
  %call23 = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v21, i64 %a1.v22)
  store i64 %call23, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i55

cont27:                                           ; preds = %i56
  br label %i57

cont32:                                           ; preds = %i59
  br label %i60

cont36:                                           ; preds = %i63
  %a0.v37 = load i64, ptr %a0, align 8
  %a1.v38 = load i64, ptr %a1, align 8
  %call39 = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v37, i64 %a1.v38)
  store i64 %call39, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i64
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
  br label %i15

i15:                                              ; preds = %i0
  br label %i31

i31:                                              ; preds = %i15
  br label %i65

i65:                                              ; preds = %i31
  store i64 0, ptr %r1, align 8
  br label %i66

i66:                                              ; preds = %i65
  store i64 0, ptr %r2, align 8
  br label %i67

i67:                                              ; preds = %i66
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r2.v)
  store i64 %cons, ptr %r0, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i68:                                              ; preds = %cont
  store i64 3, ptr %r6, align 8
  br label %i69

i69:                                              ; preds = %i68
  store i64 7, ptr %r8, align 8
  br label %i70

i70:                                              ; preds = %i69
  store i64 5, ptr %r10, align 8
  br label %i71

i71:                                              ; preds = %i70
  store i64 2, ptr %r12, align 8
  br label %i72

i72:                                              ; preds = %i71
  store i64 0, ptr %r13, align 8
  br label %i73

i73:                                              ; preds = %i72
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons1, ptr %r11, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i74:                                              ; preds = %cont4
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons5, ptr %r9, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i75:                                              ; preds = %cont8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons9, ptr %r7, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i76:                                              ; preds = %cont12
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons13, ptr %r4, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i77:                                              ; preds = %cont16
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r5, align 8
  br label %i78

i78:                                              ; preds = %i77
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %a0, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a1, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard17 = call i64 @rt_enter(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i81:                                              ; preds = %cont19
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r3, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %a0, align 8
  br label %i83

i83:                                              ; preds = %i82
  %guard20 = call i64 @rt_enter(ptr %0)
  %trip21 = icmp ne i64 %guard20, 0
  br i1 %trip21, label %exit, label %cont22

i84:                                              ; preds = %cont22
  %rr.v25 = load i64, ptr %rr, align 8
  ret i64 %rr.v25

exit:                                             ; preds = %i83, %i80, %i76, %i75, %i74, %i73, %i67
  ret i64 0

cont:                                             ; preds = %i67
  br label %i68

cont4:                                            ; preds = %i73
  br label %i74

cont8:                                            ; preds = %i74
  br label %i75

cont12:                                           ; preds = %i75
  br label %i76

cont16:                                           ; preds = %i76
  br label %i77

cont19:                                           ; preds = %i80
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i81

cont22:                                           ; preds = %i83
  %a0.v23 = load i64, ptr %a0, align 8
  %call24 = call i64 @"$list_len.0"(ptr %0, i64 %a0.v23)
  store i64 %call24, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i84
}

; Function Attrs: minsize optsize
define private i64 @"$list_len.0"(ptr %0, i64 %1) #1 {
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
  br label %i14

i7:                                               ; preds = %i4
  store i64 1, ptr %r3, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r6, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r6.v = load i64, ptr %r6, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r6.v)
  store i64 %tail, ptr %r5, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i10:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i11

i11:                                              ; preds = %i10
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r3.v, i64 %r4.v)
  store i64 %sadd, ptr %rr, align 8
  br label %i14

i14:                                              ; preds = %i13, %i6
  %rr.v6 = load i64, ptr %rr, align 8
  ret i64 %rr.v6

exit:                                             ; preds = %i11, %i9
  ret i64 0

cont:                                             ; preds = %i9
  br label %i10

cont4:                                            ; preds = %i11
  %a0.v5 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_len.0"(ptr %0, i64 %a0.v5)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i12
}

; Function Attrs: minsize optsize
define private i64 @"$apply1.4"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i16

i16:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i17

i17:                                              ; preds = %i16
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i20:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i28, label %i23

i23:                                              ; preds = %i22
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i25

i25:                                              ; preds = %i24
  store i64 5, ptr %r8, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cmp1 = icmp uge i64 %r7.v, %r8.v
  %cmpw2 = zext i1 %cmp1 to i64
  store i64 %cmpw2, ptr %rr, align 8
  br label %i27

i27:                                              ; preds = %i26
  br label %i30

i28:                                              ; preds = %i22
  store i64 0, ptr %r9, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r9.v = load i64, ptr %r9, align 8
  %head3 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head3, ptr %rr, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i30:                                              ; preds = %cont6, %i27
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i29, %i19
  ret i64 0

cont:                                             ; preds = %i19
  br label %i20

cont6:                                            ; preds = %i29
  br label %i30
}

; Function Attrs: minsize optsize
define private i64 @"$list_filter.8"(ptr %0, i64 %1, i64 %2) #1 {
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
  %r14 = alloca i64, align 8
  store i64 0, ptr %r14, align 8
  %r15 = alloca i64, align 8
  store i64 0, ptr %r15, align 8
  %r16 = alloca i64, align 8
  store i64 0, ptr %r16, align 8
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i32

i32:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i33

i33:                                              ; preds = %i32
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i39, label %i37

i37:                                              ; preds = %i36
  store i64 0, ptr %rr, align 8
  br label %i38

i38:                                              ; preds = %i37
  br label %i64

i39:                                              ; preds = %i36
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i40

i40:                                              ; preds = %i39
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i42:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i44

i44:                                              ; preds = %i43
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i45:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r4.v = load i64, ptr %r4, align 8
  %jz7 = icmp eq i64 %r4.v, 0
  br i1 %jz7, label %i58, label %i47

i47:                                              ; preds = %i46
  %r0.v8 = load i64, ptr %r0, align 8
  store i64 %r0.v8, ptr %r9, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r9.v = load i64, ptr %r9, align 8
  %head9 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head9, ptr %r8, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i49:                                              ; preds = %cont12
  %r0.v13 = load i64, ptr %r0, align 8
  store i64 %r0.v13, ptr %r13, align 8
  br label %i50

i50:                                              ; preds = %i49
  %r13.v = load i64, ptr %r13, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r13.v)
  store i64 %tail, ptr %r11, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i51:                                              ; preds = %cont16
  %r1.v17 = load i64, ptr %r1, align 8
  store i64 %r1.v17, ptr %r12, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a0, align 8
  br label %i53

i53:                                              ; preds = %i52
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %a1, align 8
  br label %i54

i54:                                              ; preds = %i53
  %guard18 = call i64 @rt_enter(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i55:                                              ; preds = %cont20
  %rr.v24 = load i64, ptr %rr, align 8
  store i64 %rr.v24, ptr %r10, align 8
  br label %i56

i56:                                              ; preds = %i55
  %r8.v = load i64, ptr %r8, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r10.v)
  store i64 %cons, ptr %rr, align 8
  %guard25 = call i64 @rt_faulted(ptr %0)
  %trip26 = icmp ne i64 %guard25, 0
  br i1 %trip26, label %exit, label %cont27

i57:                                              ; preds = %cont27
  br label %i64

i58:                                              ; preds = %i46
  %r0.v28 = load i64, ptr %r0, align 8
  store i64 %r0.v28, ptr %r16, align 8
  br label %i59

i59:                                              ; preds = %i58
  %r16.v = load i64, ptr %r16, align 8
  %tail29 = call i64 @rt_tail(ptr %0, i64 %r16.v)
  store i64 %tail29, ptr %r14, align 8
  %guard30 = call i64 @rt_faulted(ptr %0)
  %trip31 = icmp ne i64 %guard30, 0
  br i1 %trip31, label %exit, label %cont32

i60:                                              ; preds = %cont32
  %r1.v33 = load i64, ptr %r1, align 8
  store i64 %r1.v33, ptr %r15, align 8
  br label %i61

i61:                                              ; preds = %i60
  %r14.v = load i64, ptr %r14, align 8
  store i64 %r14.v, ptr %a0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %a1, align 8
  br label %i63

i63:                                              ; preds = %i62
  %guard34 = call i64 @rt_enter(ptr %0)
  %trip35 = icmp ne i64 %guard34, 0
  br i1 %trip35, label %exit, label %cont36

i64:                                              ; preds = %cont36, %i57, %i38
  %rr.v40 = load i64, ptr %rr, align 8
  ret i64 %rr.v40

exit:                                             ; preds = %i63, %i59, %i56, %i54, %i50, %i48, %i44, %i41
  ret i64 0

cont:                                             ; preds = %i41
  br label %i42

cont4:                                            ; preds = %i44
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.4"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i45

cont12:                                           ; preds = %i48
  br label %i49

cont16:                                           ; preds = %i50
  br label %i51

cont20:                                           ; preds = %i54
  %a0.v21 = load i64, ptr %a0, align 8
  %a1.v22 = load i64, ptr %a1, align 8
  %call23 = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v21, i64 %a1.v22)
  store i64 %call23, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i55

cont27:                                           ; preds = %i56
  br label %i57

cont32:                                           ; preds = %i59
  br label %i60

cont36:                                           ; preds = %i63
  %a0.v37 = load i64, ptr %a0, align 8
  %a1.v38 = load i64, ptr %a1, align 8
  %call39 = call i64 @"$list_filter.8"(ptr %0, i64 %a0.v37, i64 %a1.v38)
  store i64 %call39, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i64
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
