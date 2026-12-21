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
  br label %i0

i0:                                               ; preds = %prologue
  br label %i62

i62:                                              ; preds = %i0
  store i64 7, ptr %r1, align 8
  br label %i63

i63:                                              ; preds = %i62
  store i64 7, ptr %r3, align 8
  br label %i64

i64:                                              ; preds = %i63
  store i64 7, ptr %r5, align 8
  br label %i65

i65:                                              ; preds = %i64
  store i64 2, ptr %r7, align 8
  br label %i66

i66:                                              ; preds = %i65
  store i64 5, ptr %r9, align 8
  br label %i67

i67:                                              ; preds = %i66
  store i64 5, ptr %r11, align 8
  br label %i68

i68:                                              ; preds = %i67
  store i64 0, ptr %r12, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r11.v = load i64, ptr %r11, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r11.v, i64 %r12.v)
  store i64 %cons, ptr %r10, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i70:                                              ; preds = %cont
  %r9.v = load i64, ptr %r9, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r10.v)
  store i64 %cons1, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i71:                                              ; preds = %cont4
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r8.v)
  store i64 %cons5, ptr %r6, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i72:                                              ; preds = %cont8
  %r5.v = load i64, ptr %r5, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r6.v)
  store i64 %cons9, ptr %r4, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i73:                                              ; preds = %cont12
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r4.v)
  store i64 %cons13, ptr %r2, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i74:                                              ; preds = %cont16
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r2.v)
  store i64 %cons17, ptr %r0, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i75:                                              ; preds = %cont20
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i76

i76:                                              ; preds = %i75
  %guard21 = call i64 @rt_enter(ptr %0)
  %trip22 = icmp ne i64 %guard21, 0
  br i1 %trip22, label %exit, label %cont23

i77:                                              ; preds = %cont23
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i76, %i74, %i73, %i72, %i71, %i70, %i69
  ret i64 0

cont:                                             ; preds = %i69
  br label %i70

cont4:                                            ; preds = %i70
  br label %i71

cont8:                                            ; preds = %i71
  br label %i72

cont12:                                           ; preds = %i72
  br label %i73

cont16:                                           ; preds = %i73
  br label %i74

cont20:                                           ; preds = %i74
  br label %i75

cont23:                                           ; preds = %i76
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @encode.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i77
}

define private i64 @encode.0(ptr %0, i64 %1) {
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
  %r13 = alloca i64, align 8
  store i64 0, ptr %r13, align 8
  %r14 = alloca i64, align 8
  store i64 0, ptr %r14, align 8
  %r15 = alloca i64, align 8
  store i64 0, ptr %r15, align 8
  %r16 = alloca i64, align 8
  store i64 0, ptr %r16, align 8
  %r17 = alloca i64, align 8
  store i64 0, ptr %r17, align 8
  %r18 = alloca i64, align 8
  store i64 0, ptr %r18, align 8
  %r19 = alloca i64, align 8
  store i64 0, ptr %r19, align 8
  %r20 = alloca i64, align 8
  store i64 0, ptr %r20, align 8
  %r21 = alloca i64, align 8
  store i64 0, ptr %r21, align 8
  %r22 = alloca i64, align 8
  store i64 0, ptr %r22, align 8
  %r23 = alloca i64, align 8
  store i64 0, ptr %r23, align 8
  %r24 = alloca i64, align 8
  store i64 0, ptr %r24, align 8
  %r25 = alloca i64, align 8
  store i64 0, ptr %r25, align 8
  %r26 = alloca i64, align 8
  store i64 0, ptr %r26, align 8
  %r27 = alloca i64, align 8
  store i64 0, ptr %r27, align 8
  %r28 = alloca i64, align 8
  store i64 0, ptr %r28, align 8
  %r29 = alloca i64, align 8
  store i64 0, ptr %r29, align 8
  %r30 = alloca i64, align 8
  store i64 0, ptr %r30, align 8
  %r31 = alloca i64, align 8
  store i64 0, ptr %r31, align 8
  %r32 = alloca i64, align 8
  store i64 0, ptr %r32, align 8
  %r33 = alloca i64, align 8
  store i64 0, ptr %r33, align 8
  %r34 = alloca i64, align 8
  store i64 0, ptr %r34, align 8
  %r35 = alloca i64, align 8
  store i64 0, ptr %r35, align 8
  %r36 = alloca i64, align 8
  store i64 0, ptr %r36, align 8
  %r37 = alloca i64, align 8
  store i64 0, ptr %r37, align 8
  %r38 = alloca i64, align 8
  store i64 0, ptr %r38, align 8
  %r39 = alloca i64, align 8
  store i64 0, ptr %r39, align 8
  %r40 = alloca i64, align 8
  store i64 0, ptr %r40, align 8
  %r41 = alloca i64, align 8
  store i64 0, ptr %r41, align 8
  %r42 = alloca i64, align 8
  store i64 0, ptr %r42, align 8
  %r43 = alloca i64, align 8
  store i64 0, ptr %r43, align 8
  %r44 = alloca i64, align 8
  store i64 0, ptr %r44, align 8
  %r45 = alloca i64, align 8
  store i64 0, ptr %r45, align 8
  %r46 = alloca i64, align 8
  store i64 0, ptr %r46, align 8
  %r47 = alloca i64, align 8
  store i64 0, ptr %r47, align 8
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
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i8, label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %rr, align 8
  br label %i7

i7:                                               ; preds = %i6
  br label %i61

i8:                                               ; preds = %i5
  %r1.v1 = load i64, ptr %r1, align 8
  store i64 %r1.v1, ptr %r5, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i10:                                              ; preds = %cont
  %r1.v2 = load i64, ptr %r1, align 8
  store i64 %r1.v2, ptr %r7, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i12:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r9, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i14

i14:                                              ; preds = %i13
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i15:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r8, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r12, align 8
  br label %i17

i17:                                              ; preds = %i16
  %r12.v = load i64, ptr %r12, align 8
  %isempty10 = call i64 @rt_is_empty(ptr %0, i64 %r12.v)
  store i64 %isempty10, ptr %r11, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r11.v = load i64, ptr %r11, align 8
  %jz11 = icmp eq i64 %r11.v, 0
  br i1 %jz11, label %i21, label %i19

i19:                                              ; preds = %i18
  store i64 0, ptr %r10, align 8
  br label %i20

i20:                                              ; preds = %i19
  br label %i33

i21:                                              ; preds = %i18
  %r8.v12 = load i64, ptr %r8, align 8
  store i64 %r8.v12, ptr %r14, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r14.v = load i64, ptr %r14, align 8
  %head13 = call i64 @rt_head(ptr %0, i64 %r14.v)
  store i64 %head13, ptr %r13, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i23:                                              ; preds = %cont16
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %r16, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r16.v = load i64, ptr %r16, align 8
  %head17 = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head17, ptr %r15, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i25:                                              ; preds = %cont20
  %r13.v21 = load i64, ptr %r13, align 8
  store i64 %r13.v21, ptr %r19, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r19.v = load i64, ptr %r19, align 8
  %tail22 = call i64 @rt_tail(ptr %0, i64 %r19.v)
  store i64 %tail22, ptr %r18, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i27:                                              ; preds = %cont25
  %r18.v = load i64, ptr %r18, align 8
  %head26 = call i64 @rt_head(ptr %0, i64 %r18.v)
  store i64 %head26, ptr %r17, align 8
  %guard27 = call i64 @rt_faulted(ptr %0)
  %trip28 = icmp ne i64 %guard27, 0
  br i1 %trip28, label %exit, label %cont29

i28:                                              ; preds = %cont29
  %r8.v30 = load i64, ptr %r8, align 8
  store i64 %r8.v30, ptr %r21, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r21.v = load i64, ptr %r21, align 8
  %tail31 = call i64 @rt_tail(ptr %0, i64 %r21.v)
  store i64 %tail31, ptr %r20, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i30:                                              ; preds = %cont34
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %r22, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %r23, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r22.v = load i64, ptr %r22, align 8
  %r23.v = load i64, ptr %r23, align 8
  %cmp = icmp eq i64 %r22.v, %r23.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r10, align 8
  br label %i33

i33:                                              ; preds = %i32, %i20
  %r10.v = load i64, ptr %r10, align 8
  %jz35 = icmp eq i64 %r10.v, 0
  br i1 %jz35, label %i53, label %i34

i34:                                              ; preds = %i33
  %r8.v36 = load i64, ptr %r8, align 8
  store i64 %r8.v36, ptr %r25, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r25.v = load i64, ptr %r25, align 8
  %head37 = call i64 @rt_head(ptr %0, i64 %r25.v)
  store i64 %head37, ptr %r24, align 8
  %guard38 = call i64 @rt_faulted(ptr %0)
  %trip39 = icmp ne i64 %guard38, 0
  br i1 %trip39, label %exit, label %cont40

i36:                                              ; preds = %cont40
  %r24.v = load i64, ptr %r24, align 8
  store i64 %r24.v, ptr %r27, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r27.v = load i64, ptr %r27, align 8
  %head41 = call i64 @rt_head(ptr %0, i64 %r27.v)
  store i64 %head41, ptr %r26, align 8
  %guard42 = call i64 @rt_faulted(ptr %0)
  %trip43 = icmp ne i64 %guard42, 0
  br i1 %trip43, label %exit, label %cont44

i38:                                              ; preds = %cont44
  %r24.v45 = load i64, ptr %r24, align 8
  store i64 %r24.v45, ptr %r30, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r30.v = load i64, ptr %r30, align 8
  %tail46 = call i64 @rt_tail(ptr %0, i64 %r30.v)
  store i64 %tail46, ptr %r29, align 8
  %guard47 = call i64 @rt_faulted(ptr %0)
  %trip48 = icmp ne i64 %guard47, 0
  br i1 %trip48, label %exit, label %cont49

i40:                                              ; preds = %cont49
  %r29.v = load i64, ptr %r29, align 8
  %head50 = call i64 @rt_head(ptr %0, i64 %r29.v)
  store i64 %head50, ptr %r28, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i41:                                              ; preds = %cont53
  %r8.v54 = load i64, ptr %r8, align 8
  store i64 %r8.v54, ptr %r32, align 8
  br label %i42

i42:                                              ; preds = %i41
  %r32.v = load i64, ptr %r32, align 8
  %tail55 = call i64 @rt_tail(ptr %0, i64 %r32.v)
  store i64 %tail55, ptr %r31, align 8
  %guard56 = call i64 @rt_faulted(ptr %0)
  %trip57 = icmp ne i64 %guard56, 0
  br i1 %trip57, label %exit, label %cont58

i43:                                              ; preds = %cont58
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %r34, align 8
  br label %i44

i44:                                              ; preds = %i43
  %r28.v = load i64, ptr %r28, align 8
  store i64 %r28.v, ptr %r37, align 8
  br label %i45

i45:                                              ; preds = %i44
  store i64 1, ptr %r38, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r37.v = load i64, ptr %r37, align 8
  %r38.v = load i64, ptr %r38, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r37.v, i64 %r38.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont59

i47:                                              ; preds = %cont59
  store i64 0, ptr %r39, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r36.v = load i64, ptr %r36, align 8
  %r39.v = load i64, ptr %r39, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r36.v, i64 %r39.v)
  store i64 %cons, ptr %r35, align 8
  %guard61 = call i64 @rt_faulted(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i49:                                              ; preds = %cont63
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons64 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons64, ptr %r33, align 8
  %guard65 = call i64 @rt_faulted(ptr %0)
  %trip66 = icmp ne i64 %guard65, 0
  br i1 %trip66, label %exit, label %cont67

i50:                                              ; preds = %cont67
  %r31.v = load i64, ptr %r31, align 8
  store i64 %r31.v, ptr %r40, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r33.v = load i64, ptr %r33, align 8
  %r40.v = load i64, ptr %r40, align 8
  %cons68 = call i64 @rt_cons(ptr %0, i64 %r33.v, i64 %r40.v)
  store i64 %cons68, ptr %rr, align 8
  %guard69 = call i64 @rt_faulted(ptr %0)
  %trip70 = icmp ne i64 %guard69, 0
  br i1 %trip70, label %exit, label %cont71

i52:                                              ; preds = %cont71
  br label %i61

i53:                                              ; preds = %i33
  %r8.v72 = load i64, ptr %r8, align 8
  store i64 %r8.v72, ptr %r41, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r4.v73 = load i64, ptr %r4, align 8
  store i64 %r4.v73, ptr %r43, align 8
  br label %i55

i55:                                              ; preds = %i54
  store i64 1, ptr %r45, align 8
  br label %i56

i56:                                              ; preds = %i55
  store i64 0, ptr %r46, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r45.v = load i64, ptr %r45, align 8
  %r46.v = load i64, ptr %r46, align 8
  %cons74 = call i64 @rt_cons(ptr %0, i64 %r45.v, i64 %r46.v)
  store i64 %cons74, ptr %r44, align 8
  %guard75 = call i64 @rt_faulted(ptr %0)
  %trip76 = icmp ne i64 %guard75, 0
  br i1 %trip76, label %exit, label %cont77

i58:                                              ; preds = %cont77
  %r43.v = load i64, ptr %r43, align 8
  %r44.v = load i64, ptr %r44, align 8
  %cons78 = call i64 @rt_cons(ptr %0, i64 %r43.v, i64 %r44.v)
  store i64 %cons78, ptr %r42, align 8
  %guard79 = call i64 @rt_faulted(ptr %0)
  %trip80 = icmp ne i64 %guard79, 0
  br i1 %trip80, label %exit, label %cont81

i59:                                              ; preds = %cont81
  %r41.v = load i64, ptr %r41, align 8
  store i64 %r41.v, ptr %r47, align 8
  br label %i60

i60:                                              ; preds = %i59
  %r42.v = load i64, ptr %r42, align 8
  %r47.v = load i64, ptr %r47, align 8
  %cons82 = call i64 @rt_cons(ptr %0, i64 %r42.v, i64 %r47.v)
  store i64 %cons82, ptr %rr, align 8
  %guard83 = call i64 @rt_faulted(ptr %0)
  %trip84 = icmp ne i64 %guard83, 0
  br i1 %trip84, label %exit, label %cont85

i61:                                              ; preds = %cont85, %i52, %i7
  %rr.v86 = load i64, ptr %rr, align 8
  ret i64 %rr.v86

exit:                                             ; preds = %i60, %i58, %i57, %i51, %i49, %i48, %trap, %i42, %i40, %i39, %i37, %i35, %i29, %i27, %i26, %i24, %i22, %i14, %i11, %i9
  ret i64 0

cont:                                             ; preds = %i9
  br label %i10

cont5:                                            ; preds = %i11
  br label %i12

cont8:                                            ; preds = %i14
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @encode.0(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i15

cont16:                                           ; preds = %i22
  br label %i23

cont20:                                           ; preds = %i24
  br label %i25

cont25:                                           ; preds = %i26
  br label %i27

cont29:                                           ; preds = %i27
  br label %i28

cont34:                                           ; preds = %i29
  br label %i30

cont40:                                           ; preds = %i35
  br label %i36

cont44:                                           ; preds = %i37
  br label %i38

cont49:                                           ; preds = %i39
  br label %i40

cont53:                                           ; preds = %i40
  br label %i41

cont58:                                           ; preds = %i42
  br label %i43

trap:                                             ; preds = %i46
  %trap60 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont59:                                           ; preds = %i46
  store i64 %res, ptr %r36, align 8
  br label %i47

cont63:                                           ; preds = %i48
  br label %i49

cont67:                                           ; preds = %i49
  br label %i50

cont71:                                           ; preds = %i51
  br label %i52

cont77:                                           ; preds = %i57
  br label %i58

cont81:                                           ; preds = %i58
  br label %i59

cont85:                                           ; preds = %i60
  br label %i61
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
  br label %i0

i0:                                               ; preds = %prologue
  br label %i62

i62:                                              ; preds = %i0
  store i64 7, ptr %r1, align 8
  br label %i63

i63:                                              ; preds = %i62
  store i64 7, ptr %r3, align 8
  br label %i64

i64:                                              ; preds = %i63
  store i64 7, ptr %r5, align 8
  br label %i65

i65:                                              ; preds = %i64
  store i64 2, ptr %r7, align 8
  br label %i66

i66:                                              ; preds = %i65
  store i64 5, ptr %r9, align 8
  br label %i67

i67:                                              ; preds = %i66
  store i64 5, ptr %r11, align 8
  br label %i68

i68:                                              ; preds = %i67
  store i64 0, ptr %r12, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r11.v = load i64, ptr %r11, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r11.v, i64 %r12.v)
  store i64 %cons, ptr %r10, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i70:                                              ; preds = %cont
  %r9.v = load i64, ptr %r9, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r10.v)
  store i64 %cons1, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i71:                                              ; preds = %cont4
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r8.v)
  store i64 %cons5, ptr %r6, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i72:                                              ; preds = %cont8
  %r5.v = load i64, ptr %r5, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r6.v)
  store i64 %cons9, ptr %r4, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i73:                                              ; preds = %cont12
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r4.v)
  store i64 %cons13, ptr %r2, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i74:                                              ; preds = %cont16
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r2.v)
  store i64 %cons17, ptr %r0, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i75:                                              ; preds = %cont20
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i76

i76:                                              ; preds = %i75
  %guard21 = call i64 @rt_enter(ptr %0)
  %trip22 = icmp ne i64 %guard21, 0
  br i1 %trip22, label %exit, label %cont23

i77:                                              ; preds = %cont23
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i76, %i74, %i73, %i72, %i71, %i70, %i69
  ret i64 0

cont:                                             ; preds = %i69
  br label %i70

cont4:                                            ; preds = %i70
  br label %i71

cont8:                                            ; preds = %i71
  br label %i72

cont12:                                           ; preds = %i72
  br label %i73

cont16:                                           ; preds = %i73
  br label %i74

cont20:                                           ; preds = %i74
  br label %i75

cont23:                                           ; preds = %i76
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @encode.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i77
}

; Function Attrs: optsize
define private i64 @encode.0(ptr %0, i64 %1) #1 {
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
  %r13 = alloca i64, align 8
  store i64 0, ptr %r13, align 8
  %r14 = alloca i64, align 8
  store i64 0, ptr %r14, align 8
  %r15 = alloca i64, align 8
  store i64 0, ptr %r15, align 8
  %r16 = alloca i64, align 8
  store i64 0, ptr %r16, align 8
  %r17 = alloca i64, align 8
  store i64 0, ptr %r17, align 8
  %r18 = alloca i64, align 8
  store i64 0, ptr %r18, align 8
  %r19 = alloca i64, align 8
  store i64 0, ptr %r19, align 8
  %r20 = alloca i64, align 8
  store i64 0, ptr %r20, align 8
  %r21 = alloca i64, align 8
  store i64 0, ptr %r21, align 8
  %r22 = alloca i64, align 8
  store i64 0, ptr %r22, align 8
  %r23 = alloca i64, align 8
  store i64 0, ptr %r23, align 8
  %r24 = alloca i64, align 8
  store i64 0, ptr %r24, align 8
  %r25 = alloca i64, align 8
  store i64 0, ptr %r25, align 8
  %r26 = alloca i64, align 8
  store i64 0, ptr %r26, align 8
  %r27 = alloca i64, align 8
  store i64 0, ptr %r27, align 8
  %r28 = alloca i64, align 8
  store i64 0, ptr %r28, align 8
  %r29 = alloca i64, align 8
  store i64 0, ptr %r29, align 8
  %r30 = alloca i64, align 8
  store i64 0, ptr %r30, align 8
  %r31 = alloca i64, align 8
  store i64 0, ptr %r31, align 8
  %r32 = alloca i64, align 8
  store i64 0, ptr %r32, align 8
  %r33 = alloca i64, align 8
  store i64 0, ptr %r33, align 8
  %r34 = alloca i64, align 8
  store i64 0, ptr %r34, align 8
  %r35 = alloca i64, align 8
  store i64 0, ptr %r35, align 8
  %r36 = alloca i64, align 8
  store i64 0, ptr %r36, align 8
  %r37 = alloca i64, align 8
  store i64 0, ptr %r37, align 8
  %r38 = alloca i64, align 8
  store i64 0, ptr %r38, align 8
  %r39 = alloca i64, align 8
  store i64 0, ptr %r39, align 8
  %r40 = alloca i64, align 8
  store i64 0, ptr %r40, align 8
  %r41 = alloca i64, align 8
  store i64 0, ptr %r41, align 8
  %r42 = alloca i64, align 8
  store i64 0, ptr %r42, align 8
  %r43 = alloca i64, align 8
  store i64 0, ptr %r43, align 8
  %r44 = alloca i64, align 8
  store i64 0, ptr %r44, align 8
  %r45 = alloca i64, align 8
  store i64 0, ptr %r45, align 8
  %r46 = alloca i64, align 8
  store i64 0, ptr %r46, align 8
  %r47 = alloca i64, align 8
  store i64 0, ptr %r47, align 8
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
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i8, label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %rr, align 8
  br label %i7

i7:                                               ; preds = %i6
  br label %i61

i8:                                               ; preds = %i5
  %r1.v1 = load i64, ptr %r1, align 8
  store i64 %r1.v1, ptr %r5, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i10:                                              ; preds = %cont
  %r1.v2 = load i64, ptr %r1, align 8
  store i64 %r1.v2, ptr %r7, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i12:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r9, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i14

i14:                                              ; preds = %i13
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i15:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r8, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r12, align 8
  br label %i17

i17:                                              ; preds = %i16
  %r12.v = load i64, ptr %r12, align 8
  %isempty10 = call i64 @rt_is_empty(ptr %0, i64 %r12.v)
  store i64 %isempty10, ptr %r11, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r11.v = load i64, ptr %r11, align 8
  %jz11 = icmp eq i64 %r11.v, 0
  br i1 %jz11, label %i21, label %i19

i19:                                              ; preds = %i18
  store i64 0, ptr %r10, align 8
  br label %i20

i20:                                              ; preds = %i19
  br label %i33

i21:                                              ; preds = %i18
  %r8.v12 = load i64, ptr %r8, align 8
  store i64 %r8.v12, ptr %r14, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r14.v = load i64, ptr %r14, align 8
  %head13 = call i64 @rt_head(ptr %0, i64 %r14.v)
  store i64 %head13, ptr %r13, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i23:                                              ; preds = %cont16
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %r16, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r16.v = load i64, ptr %r16, align 8
  %head17 = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head17, ptr %r15, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i25:                                              ; preds = %cont20
  %r13.v21 = load i64, ptr %r13, align 8
  store i64 %r13.v21, ptr %r19, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r19.v = load i64, ptr %r19, align 8
  %tail22 = call i64 @rt_tail(ptr %0, i64 %r19.v)
  store i64 %tail22, ptr %r18, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i27:                                              ; preds = %cont25
  %r18.v = load i64, ptr %r18, align 8
  %head26 = call i64 @rt_head(ptr %0, i64 %r18.v)
  store i64 %head26, ptr %r17, align 8
  %guard27 = call i64 @rt_faulted(ptr %0)
  %trip28 = icmp ne i64 %guard27, 0
  br i1 %trip28, label %exit, label %cont29

i28:                                              ; preds = %cont29
  %r8.v30 = load i64, ptr %r8, align 8
  store i64 %r8.v30, ptr %r21, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r21.v = load i64, ptr %r21, align 8
  %tail31 = call i64 @rt_tail(ptr %0, i64 %r21.v)
  store i64 %tail31, ptr %r20, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i30:                                              ; preds = %cont34
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %r22, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %r23, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r22.v = load i64, ptr %r22, align 8
  %r23.v = load i64, ptr %r23, align 8
  %cmp = icmp eq i64 %r22.v, %r23.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r10, align 8
  br label %i33

i33:                                              ; preds = %i32, %i20
  %r10.v = load i64, ptr %r10, align 8
  %jz35 = icmp eq i64 %r10.v, 0
  br i1 %jz35, label %i53, label %i34

i34:                                              ; preds = %i33
  %r8.v36 = load i64, ptr %r8, align 8
  store i64 %r8.v36, ptr %r25, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r25.v = load i64, ptr %r25, align 8
  %head37 = call i64 @rt_head(ptr %0, i64 %r25.v)
  store i64 %head37, ptr %r24, align 8
  %guard38 = call i64 @rt_faulted(ptr %0)
  %trip39 = icmp ne i64 %guard38, 0
  br i1 %trip39, label %exit, label %cont40

i36:                                              ; preds = %cont40
  %r24.v = load i64, ptr %r24, align 8
  store i64 %r24.v, ptr %r27, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r27.v = load i64, ptr %r27, align 8
  %head41 = call i64 @rt_head(ptr %0, i64 %r27.v)
  store i64 %head41, ptr %r26, align 8
  %guard42 = call i64 @rt_faulted(ptr %0)
  %trip43 = icmp ne i64 %guard42, 0
  br i1 %trip43, label %exit, label %cont44

i38:                                              ; preds = %cont44
  %r24.v45 = load i64, ptr %r24, align 8
  store i64 %r24.v45, ptr %r30, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r30.v = load i64, ptr %r30, align 8
  %tail46 = call i64 @rt_tail(ptr %0, i64 %r30.v)
  store i64 %tail46, ptr %r29, align 8
  %guard47 = call i64 @rt_faulted(ptr %0)
  %trip48 = icmp ne i64 %guard47, 0
  br i1 %trip48, label %exit, label %cont49

i40:                                              ; preds = %cont49
  %r29.v = load i64, ptr %r29, align 8
  %head50 = call i64 @rt_head(ptr %0, i64 %r29.v)
  store i64 %head50, ptr %r28, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i41:                                              ; preds = %cont53
  %r8.v54 = load i64, ptr %r8, align 8
  store i64 %r8.v54, ptr %r32, align 8
  br label %i42

i42:                                              ; preds = %i41
  %r32.v = load i64, ptr %r32, align 8
  %tail55 = call i64 @rt_tail(ptr %0, i64 %r32.v)
  store i64 %tail55, ptr %r31, align 8
  %guard56 = call i64 @rt_faulted(ptr %0)
  %trip57 = icmp ne i64 %guard56, 0
  br i1 %trip57, label %exit, label %cont58

i43:                                              ; preds = %cont58
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %r34, align 8
  br label %i44

i44:                                              ; preds = %i43
  %r28.v = load i64, ptr %r28, align 8
  store i64 %r28.v, ptr %r37, align 8
  br label %i45

i45:                                              ; preds = %i44
  store i64 1, ptr %r38, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r37.v = load i64, ptr %r37, align 8
  %r38.v = load i64, ptr %r38, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r37.v, i64 %r38.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont59

i47:                                              ; preds = %cont59
  store i64 0, ptr %r39, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r36.v = load i64, ptr %r36, align 8
  %r39.v = load i64, ptr %r39, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r36.v, i64 %r39.v)
  store i64 %cons, ptr %r35, align 8
  %guard61 = call i64 @rt_faulted(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i49:                                              ; preds = %cont63
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons64 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons64, ptr %r33, align 8
  %guard65 = call i64 @rt_faulted(ptr %0)
  %trip66 = icmp ne i64 %guard65, 0
  br i1 %trip66, label %exit, label %cont67

i50:                                              ; preds = %cont67
  %r31.v = load i64, ptr %r31, align 8
  store i64 %r31.v, ptr %r40, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r33.v = load i64, ptr %r33, align 8
  %r40.v = load i64, ptr %r40, align 8
  %cons68 = call i64 @rt_cons(ptr %0, i64 %r33.v, i64 %r40.v)
  store i64 %cons68, ptr %rr, align 8
  %guard69 = call i64 @rt_faulted(ptr %0)
  %trip70 = icmp ne i64 %guard69, 0
  br i1 %trip70, label %exit, label %cont71

i52:                                              ; preds = %cont71
  br label %i61

i53:                                              ; preds = %i33
  %r8.v72 = load i64, ptr %r8, align 8
  store i64 %r8.v72, ptr %r41, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r4.v73 = load i64, ptr %r4, align 8
  store i64 %r4.v73, ptr %r43, align 8
  br label %i55

i55:                                              ; preds = %i54
  store i64 1, ptr %r45, align 8
  br label %i56

i56:                                              ; preds = %i55
  store i64 0, ptr %r46, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r45.v = load i64, ptr %r45, align 8
  %r46.v = load i64, ptr %r46, align 8
  %cons74 = call i64 @rt_cons(ptr %0, i64 %r45.v, i64 %r46.v)
  store i64 %cons74, ptr %r44, align 8
  %guard75 = call i64 @rt_faulted(ptr %0)
  %trip76 = icmp ne i64 %guard75, 0
  br i1 %trip76, label %exit, label %cont77

i58:                                              ; preds = %cont77
  %r43.v = load i64, ptr %r43, align 8
  %r44.v = load i64, ptr %r44, align 8
  %cons78 = call i64 @rt_cons(ptr %0, i64 %r43.v, i64 %r44.v)
  store i64 %cons78, ptr %r42, align 8
  %guard79 = call i64 @rt_faulted(ptr %0)
  %trip80 = icmp ne i64 %guard79, 0
  br i1 %trip80, label %exit, label %cont81

i59:                                              ; preds = %cont81
  %r41.v = load i64, ptr %r41, align 8
  store i64 %r41.v, ptr %r47, align 8
  br label %i60

i60:                                              ; preds = %i59
  %r42.v = load i64, ptr %r42, align 8
  %r47.v = load i64, ptr %r47, align 8
  %cons82 = call i64 @rt_cons(ptr %0, i64 %r42.v, i64 %r47.v)
  store i64 %cons82, ptr %rr, align 8
  %guard83 = call i64 @rt_faulted(ptr %0)
  %trip84 = icmp ne i64 %guard83, 0
  br i1 %trip84, label %exit, label %cont85

i61:                                              ; preds = %cont85, %i52, %i7
  %rr.v86 = load i64, ptr %rr, align 8
  ret i64 %rr.v86

exit:                                             ; preds = %i60, %i58, %i57, %i51, %i49, %i48, %trap, %i42, %i40, %i39, %i37, %i35, %i29, %i27, %i26, %i24, %i22, %i14, %i11, %i9
  ret i64 0

cont:                                             ; preds = %i9
  br label %i10

cont5:                                            ; preds = %i11
  br label %i12

cont8:                                            ; preds = %i14
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @encode.0(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i15

cont16:                                           ; preds = %i22
  br label %i23

cont20:                                           ; preds = %i24
  br label %i25

cont25:                                           ; preds = %i26
  br label %i27

cont29:                                           ; preds = %i27
  br label %i28

cont34:                                           ; preds = %i29
  br label %i30

cont40:                                           ; preds = %i35
  br label %i36

cont44:                                           ; preds = %i37
  br label %i38

cont49:                                           ; preds = %i39
  br label %i40

cont53:                                           ; preds = %i40
  br label %i41

cont58:                                           ; preds = %i42
  br label %i43

trap:                                             ; preds = %i46
  %trap60 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont59:                                           ; preds = %i46
  store i64 %res, ptr %r36, align 8
  br label %i47

cont63:                                           ; preds = %i48
  br label %i49

cont67:                                           ; preds = %i49
  br label %i50

cont71:                                           ; preds = %i51
  br label %i52

cont77:                                           ; preds = %i57
  br label %i58

cont81:                                           ; preds = %i58
  br label %i59

cont85:                                           ; preds = %i60
  br label %i61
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
  br label %i0

i0:                                               ; preds = %prologue
  br label %i62

i62:                                              ; preds = %i0
  store i64 7, ptr %r1, align 8
  br label %i63

i63:                                              ; preds = %i62
  store i64 7, ptr %r3, align 8
  br label %i64

i64:                                              ; preds = %i63
  store i64 7, ptr %r5, align 8
  br label %i65

i65:                                              ; preds = %i64
  store i64 2, ptr %r7, align 8
  br label %i66

i66:                                              ; preds = %i65
  store i64 5, ptr %r9, align 8
  br label %i67

i67:                                              ; preds = %i66
  store i64 5, ptr %r11, align 8
  br label %i68

i68:                                              ; preds = %i67
  store i64 0, ptr %r12, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r11.v = load i64, ptr %r11, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r11.v, i64 %r12.v)
  store i64 %cons, ptr %r10, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i70:                                              ; preds = %cont
  %r9.v = load i64, ptr %r9, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r10.v)
  store i64 %cons1, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i71:                                              ; preds = %cont4
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r8.v)
  store i64 %cons5, ptr %r6, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i72:                                              ; preds = %cont8
  %r5.v = load i64, ptr %r5, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r6.v)
  store i64 %cons9, ptr %r4, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i73:                                              ; preds = %cont12
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r4.v)
  store i64 %cons13, ptr %r2, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i74:                                              ; preds = %cont16
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r2.v)
  store i64 %cons17, ptr %r0, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i75:                                              ; preds = %cont20
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i76

i76:                                              ; preds = %i75
  %guard21 = call i64 @rt_enter(ptr %0)
  %trip22 = icmp ne i64 %guard21, 0
  br i1 %trip22, label %exit, label %cont23

i77:                                              ; preds = %cont23
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i76, %i74, %i73, %i72, %i71, %i70, %i69
  ret i64 0

cont:                                             ; preds = %i69
  br label %i70

cont4:                                            ; preds = %i70
  br label %i71

cont8:                                            ; preds = %i71
  br label %i72

cont12:                                           ; preds = %i72
  br label %i73

cont16:                                           ; preds = %i73
  br label %i74

cont20:                                           ; preds = %i74
  br label %i75

cont23:                                           ; preds = %i76
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @encode.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i77
}

; Function Attrs: minsize optsize
define private i64 @encode.0(ptr %0, i64 %1) #1 {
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
  %r13 = alloca i64, align 8
  store i64 0, ptr %r13, align 8
  %r14 = alloca i64, align 8
  store i64 0, ptr %r14, align 8
  %r15 = alloca i64, align 8
  store i64 0, ptr %r15, align 8
  %r16 = alloca i64, align 8
  store i64 0, ptr %r16, align 8
  %r17 = alloca i64, align 8
  store i64 0, ptr %r17, align 8
  %r18 = alloca i64, align 8
  store i64 0, ptr %r18, align 8
  %r19 = alloca i64, align 8
  store i64 0, ptr %r19, align 8
  %r20 = alloca i64, align 8
  store i64 0, ptr %r20, align 8
  %r21 = alloca i64, align 8
  store i64 0, ptr %r21, align 8
  %r22 = alloca i64, align 8
  store i64 0, ptr %r22, align 8
  %r23 = alloca i64, align 8
  store i64 0, ptr %r23, align 8
  %r24 = alloca i64, align 8
  store i64 0, ptr %r24, align 8
  %r25 = alloca i64, align 8
  store i64 0, ptr %r25, align 8
  %r26 = alloca i64, align 8
  store i64 0, ptr %r26, align 8
  %r27 = alloca i64, align 8
  store i64 0, ptr %r27, align 8
  %r28 = alloca i64, align 8
  store i64 0, ptr %r28, align 8
  %r29 = alloca i64, align 8
  store i64 0, ptr %r29, align 8
  %r30 = alloca i64, align 8
  store i64 0, ptr %r30, align 8
  %r31 = alloca i64, align 8
  store i64 0, ptr %r31, align 8
  %r32 = alloca i64, align 8
  store i64 0, ptr %r32, align 8
  %r33 = alloca i64, align 8
  store i64 0, ptr %r33, align 8
  %r34 = alloca i64, align 8
  store i64 0, ptr %r34, align 8
  %r35 = alloca i64, align 8
  store i64 0, ptr %r35, align 8
  %r36 = alloca i64, align 8
  store i64 0, ptr %r36, align 8
  %r37 = alloca i64, align 8
  store i64 0, ptr %r37, align 8
  %r38 = alloca i64, align 8
  store i64 0, ptr %r38, align 8
  %r39 = alloca i64, align 8
  store i64 0, ptr %r39, align 8
  %r40 = alloca i64, align 8
  store i64 0, ptr %r40, align 8
  %r41 = alloca i64, align 8
  store i64 0, ptr %r41, align 8
  %r42 = alloca i64, align 8
  store i64 0, ptr %r42, align 8
  %r43 = alloca i64, align 8
  store i64 0, ptr %r43, align 8
  %r44 = alloca i64, align 8
  store i64 0, ptr %r44, align 8
  %r45 = alloca i64, align 8
  store i64 0, ptr %r45, align 8
  %r46 = alloca i64, align 8
  store i64 0, ptr %r46, align 8
  %r47 = alloca i64, align 8
  store i64 0, ptr %r47, align 8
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
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i8, label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %rr, align 8
  br label %i7

i7:                                               ; preds = %i6
  br label %i61

i8:                                               ; preds = %i5
  %r1.v1 = load i64, ptr %r1, align 8
  store i64 %r1.v1, ptr %r5, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i10:                                              ; preds = %cont
  %r1.v2 = load i64, ptr %r1, align 8
  store i64 %r1.v2, ptr %r7, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i12:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r9, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i14

i14:                                              ; preds = %i13
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i15:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r8, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r12, align 8
  br label %i17

i17:                                              ; preds = %i16
  %r12.v = load i64, ptr %r12, align 8
  %isempty10 = call i64 @rt_is_empty(ptr %0, i64 %r12.v)
  store i64 %isempty10, ptr %r11, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r11.v = load i64, ptr %r11, align 8
  %jz11 = icmp eq i64 %r11.v, 0
  br i1 %jz11, label %i21, label %i19

i19:                                              ; preds = %i18
  store i64 0, ptr %r10, align 8
  br label %i20

i20:                                              ; preds = %i19
  br label %i33

i21:                                              ; preds = %i18
  %r8.v12 = load i64, ptr %r8, align 8
  store i64 %r8.v12, ptr %r14, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r14.v = load i64, ptr %r14, align 8
  %head13 = call i64 @rt_head(ptr %0, i64 %r14.v)
  store i64 %head13, ptr %r13, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i23:                                              ; preds = %cont16
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %r16, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r16.v = load i64, ptr %r16, align 8
  %head17 = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head17, ptr %r15, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i25:                                              ; preds = %cont20
  %r13.v21 = load i64, ptr %r13, align 8
  store i64 %r13.v21, ptr %r19, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r19.v = load i64, ptr %r19, align 8
  %tail22 = call i64 @rt_tail(ptr %0, i64 %r19.v)
  store i64 %tail22, ptr %r18, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i27:                                              ; preds = %cont25
  %r18.v = load i64, ptr %r18, align 8
  %head26 = call i64 @rt_head(ptr %0, i64 %r18.v)
  store i64 %head26, ptr %r17, align 8
  %guard27 = call i64 @rt_faulted(ptr %0)
  %trip28 = icmp ne i64 %guard27, 0
  br i1 %trip28, label %exit, label %cont29

i28:                                              ; preds = %cont29
  %r8.v30 = load i64, ptr %r8, align 8
  store i64 %r8.v30, ptr %r21, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r21.v = load i64, ptr %r21, align 8
  %tail31 = call i64 @rt_tail(ptr %0, i64 %r21.v)
  store i64 %tail31, ptr %r20, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i30:                                              ; preds = %cont34
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %r22, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %r23, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r22.v = load i64, ptr %r22, align 8
  %r23.v = load i64, ptr %r23, align 8
  %cmp = icmp eq i64 %r22.v, %r23.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r10, align 8
  br label %i33

i33:                                              ; preds = %i32, %i20
  %r10.v = load i64, ptr %r10, align 8
  %jz35 = icmp eq i64 %r10.v, 0
  br i1 %jz35, label %i53, label %i34

i34:                                              ; preds = %i33
  %r8.v36 = load i64, ptr %r8, align 8
  store i64 %r8.v36, ptr %r25, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r25.v = load i64, ptr %r25, align 8
  %head37 = call i64 @rt_head(ptr %0, i64 %r25.v)
  store i64 %head37, ptr %r24, align 8
  %guard38 = call i64 @rt_faulted(ptr %0)
  %trip39 = icmp ne i64 %guard38, 0
  br i1 %trip39, label %exit, label %cont40

i36:                                              ; preds = %cont40
  %r24.v = load i64, ptr %r24, align 8
  store i64 %r24.v, ptr %r27, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r27.v = load i64, ptr %r27, align 8
  %head41 = call i64 @rt_head(ptr %0, i64 %r27.v)
  store i64 %head41, ptr %r26, align 8
  %guard42 = call i64 @rt_faulted(ptr %0)
  %trip43 = icmp ne i64 %guard42, 0
  br i1 %trip43, label %exit, label %cont44

i38:                                              ; preds = %cont44
  %r24.v45 = load i64, ptr %r24, align 8
  store i64 %r24.v45, ptr %r30, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r30.v = load i64, ptr %r30, align 8
  %tail46 = call i64 @rt_tail(ptr %0, i64 %r30.v)
  store i64 %tail46, ptr %r29, align 8
  %guard47 = call i64 @rt_faulted(ptr %0)
  %trip48 = icmp ne i64 %guard47, 0
  br i1 %trip48, label %exit, label %cont49

i40:                                              ; preds = %cont49
  %r29.v = load i64, ptr %r29, align 8
  %head50 = call i64 @rt_head(ptr %0, i64 %r29.v)
  store i64 %head50, ptr %r28, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i41:                                              ; preds = %cont53
  %r8.v54 = load i64, ptr %r8, align 8
  store i64 %r8.v54, ptr %r32, align 8
  br label %i42

i42:                                              ; preds = %i41
  %r32.v = load i64, ptr %r32, align 8
  %tail55 = call i64 @rt_tail(ptr %0, i64 %r32.v)
  store i64 %tail55, ptr %r31, align 8
  %guard56 = call i64 @rt_faulted(ptr %0)
  %trip57 = icmp ne i64 %guard56, 0
  br i1 %trip57, label %exit, label %cont58

i43:                                              ; preds = %cont58
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %r34, align 8
  br label %i44

i44:                                              ; preds = %i43
  %r28.v = load i64, ptr %r28, align 8
  store i64 %r28.v, ptr %r37, align 8
  br label %i45

i45:                                              ; preds = %i44
  store i64 1, ptr %r38, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r37.v = load i64, ptr %r37, align 8
  %r38.v = load i64, ptr %r38, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r37.v, i64 %r38.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont59

i47:                                              ; preds = %cont59
  store i64 0, ptr %r39, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r36.v = load i64, ptr %r36, align 8
  %r39.v = load i64, ptr %r39, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r36.v, i64 %r39.v)
  store i64 %cons, ptr %r35, align 8
  %guard61 = call i64 @rt_faulted(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i49:                                              ; preds = %cont63
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons64 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons64, ptr %r33, align 8
  %guard65 = call i64 @rt_faulted(ptr %0)
  %trip66 = icmp ne i64 %guard65, 0
  br i1 %trip66, label %exit, label %cont67

i50:                                              ; preds = %cont67
  %r31.v = load i64, ptr %r31, align 8
  store i64 %r31.v, ptr %r40, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r33.v = load i64, ptr %r33, align 8
  %r40.v = load i64, ptr %r40, align 8
  %cons68 = call i64 @rt_cons(ptr %0, i64 %r33.v, i64 %r40.v)
  store i64 %cons68, ptr %rr, align 8
  %guard69 = call i64 @rt_faulted(ptr %0)
  %trip70 = icmp ne i64 %guard69, 0
  br i1 %trip70, label %exit, label %cont71

i52:                                              ; preds = %cont71
  br label %i61

i53:                                              ; preds = %i33
  %r8.v72 = load i64, ptr %r8, align 8
  store i64 %r8.v72, ptr %r41, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r4.v73 = load i64, ptr %r4, align 8
  store i64 %r4.v73, ptr %r43, align 8
  br label %i55

i55:                                              ; preds = %i54
  store i64 1, ptr %r45, align 8
  br label %i56

i56:                                              ; preds = %i55
  store i64 0, ptr %r46, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r45.v = load i64, ptr %r45, align 8
  %r46.v = load i64, ptr %r46, align 8
  %cons74 = call i64 @rt_cons(ptr %0, i64 %r45.v, i64 %r46.v)
  store i64 %cons74, ptr %r44, align 8
  %guard75 = call i64 @rt_faulted(ptr %0)
  %trip76 = icmp ne i64 %guard75, 0
  br i1 %trip76, label %exit, label %cont77

i58:                                              ; preds = %cont77
  %r43.v = load i64, ptr %r43, align 8
  %r44.v = load i64, ptr %r44, align 8
  %cons78 = call i64 @rt_cons(ptr %0, i64 %r43.v, i64 %r44.v)
  store i64 %cons78, ptr %r42, align 8
  %guard79 = call i64 @rt_faulted(ptr %0)
  %trip80 = icmp ne i64 %guard79, 0
  br i1 %trip80, label %exit, label %cont81

i59:                                              ; preds = %cont81
  %r41.v = load i64, ptr %r41, align 8
  store i64 %r41.v, ptr %r47, align 8
  br label %i60

i60:                                              ; preds = %i59
  %r42.v = load i64, ptr %r42, align 8
  %r47.v = load i64, ptr %r47, align 8
  %cons82 = call i64 @rt_cons(ptr %0, i64 %r42.v, i64 %r47.v)
  store i64 %cons82, ptr %rr, align 8
  %guard83 = call i64 @rt_faulted(ptr %0)
  %trip84 = icmp ne i64 %guard83, 0
  br i1 %trip84, label %exit, label %cont85

i61:                                              ; preds = %cont85, %i52, %i7
  %rr.v86 = load i64, ptr %rr, align 8
  ret i64 %rr.v86

exit:                                             ; preds = %i60, %i58, %i57, %i51, %i49, %i48, %trap, %i42, %i40, %i39, %i37, %i35, %i29, %i27, %i26, %i24, %i22, %i14, %i11, %i9
  ret i64 0

cont:                                             ; preds = %i9
  br label %i10

cont5:                                            ; preds = %i11
  br label %i12

cont8:                                            ; preds = %i14
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @encode.0(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i15

cont16:                                           ; preds = %i22
  br label %i23

cont20:                                           ; preds = %i24
  br label %i25

cont25:                                           ; preds = %i26
  br label %i27

cont29:                                           ; preds = %i27
  br label %i28

cont34:                                           ; preds = %i29
  br label %i30

cont40:                                           ; preds = %i35
  br label %i36

cont44:                                           ; preds = %i37
  br label %i38

cont49:                                           ; preds = %i39
  br label %i40

cont53:                                           ; preds = %i40
  br label %i41

cont58:                                           ; preds = %i42
  br label %i43

trap:                                             ; preds = %i46
  %trap60 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont59:                                           ; preds = %i46
  store i64 %res, ptr %r36, align 8
  br label %i47

cont63:                                           ; preds = %i48
  br label %i49

cont67:                                           ; preds = %i49
  br label %i50

cont71:                                           ; preds = %i51
  br label %i52

cont77:                                           ; preds = %i57
  br label %i58

cont81:                                           ; preds = %i58
  br label %i59

cont85:                                           ; preds = %i60
  br label %i61
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
