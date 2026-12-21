;; example-shapes
;; source:
;;   enum Shape { Square(Nat), Rect(Nat, Nat) }
;;
;;   fn area(s: Shape) -> Nat {
;;       match s {
;;           Shape::Square(n) => n * n,
;;           Shape::Rect(w, h) => w * h,
;;       }
;;   }
;;
;;   [Shape::Square(3), Shape::Rect(2, 5)].map(area).sum()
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i36

i36:                                              ; preds = %i0
  br label %i60

i60:                                              ; preds = %i36
  br label %i76

i76:                                              ; preds = %i60
  store i64 0, ptr %r4, align 8
  br label %i77

i77:                                              ; preds = %i76
  store i64 3, ptr %r6, align 8
  br label %i78

i78:                                              ; preds = %i77
  store i64 0, ptr %r7, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons, ptr %r5, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i80:                                              ; preds = %cont
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons1, ptr %r3, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i81:                                              ; preds = %cont4
  store i64 1, ptr %r10, align 8
  br label %i82

i82:                                              ; preds = %i81
  store i64 2, ptr %r12, align 8
  br label %i83

i83:                                              ; preds = %i82
  store i64 5, ptr %r14, align 8
  br label %i84

i84:                                              ; preds = %i83
  store i64 0, ptr %r15, align 8
  br label %i85

i85:                                              ; preds = %i84
  %r14.v = load i64, ptr %r14, align 8
  %r15.v = load i64, ptr %r15, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r15.v)
  store i64 %cons5, ptr %r13, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i86:                                              ; preds = %cont8
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons9, ptr %r11, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i87:                                              ; preds = %cont12
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons13, ptr %r9, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i88:                                              ; preds = %cont16
  store i64 0, ptr %r16, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r9.v = load i64, ptr %r9, align 8
  %r16.v = load i64, ptr %r16, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r16.v)
  store i64 %cons17, ptr %r8, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i90:                                              ; preds = %cont20
  %r3.v = load i64, ptr %r3, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons21 = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r8.v)
  store i64 %cons21, ptr %r1, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i91:                                              ; preds = %cont24
  store i64 0, ptr %r17, align 8
  br label %i92

i92:                                              ; preds = %i91
  store i64 0, ptr %r18, align 8
  br label %i93

i93:                                              ; preds = %i92
  %r17.v = load i64, ptr %r17, align 8
  %r18.v = load i64, ptr %r18, align 8
  %cons25 = call i64 @rt_cons(ptr %0, i64 %r17.v, i64 %r18.v)
  store i64 %cons25, ptr %r2, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i94:                                              ; preds = %cont28
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i95

i95:                                              ; preds = %i94
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a1, align 8
  br label %i96

i96:                                              ; preds = %i95
  %guard29 = call i64 @rt_enter(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i97:                                              ; preds = %cont31
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i98

i98:                                              ; preds = %i97
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i99

i99:                                              ; preds = %i98
  %guard32 = call i64 @rt_enter(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i100:                                             ; preds = %cont34
  %rr.v37 = load i64, ptr %rr, align 8
  ret i64 %rr.v37

exit:                                             ; preds = %i99, %i96, %i93, %i90, %i89, %i87, %i86, %i85, %i80, %i79
  ret i64 0

cont:                                             ; preds = %i79
  br label %i80

cont4:                                            ; preds = %i80
  br label %i81

cont8:                                            ; preds = %i85
  br label %i86

cont12:                                           ; preds = %i86
  br label %i87

cont16:                                           ; preds = %i87
  br label %i88

cont20:                                           ; preds = %i89
  br label %i90

cont24:                                           ; preds = %i90
  br label %i91

cont28:                                           ; preds = %i93
  br label %i94

cont31:                                           ; preds = %i96
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_map.6"(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i97

cont34:                                           ; preds = %i99
  %a0.v35 = load i64, ptr %a0, align 8
  %call36 = call i64 @"$list_nat_sum.10"(ptr %0, i64 %a0.v35)
  store i64 %call36, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i100
}

define private i64 @"$apply1.0"(ptr %0, i64 %1, i64 %2) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i5:                                               ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i33, label %i8

i8:                                               ; preds = %i7
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r10, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r10.v = load i64, ptr %r10, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r10.v)
  store i64 %head1, ptr %r9, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  store i64 0, ptr %r11, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r9.v = load i64, ptr %r9, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cmp5 = icmp eq i64 %r9.v, %r11.v
  %cmpw6 = zext i1 %cmp5 to i64
  store i64 %cmpw6, ptr %r8, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r8.v = load i64, ptr %r8, align 8
  %jz7 = icmp eq i64 %r8.v, 0
  br i1 %jz7, label %i22, label %i15

i15:                                              ; preds = %i14
  %r7.v8 = load i64, ptr %r7, align 8
  store i64 %r7.v8, ptr %r14, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r13, align 8
  %guard9 = call i64 @rt_faulted(ptr %0)
  %trip10 = icmp ne i64 %guard9, 0
  br i1 %trip10, label %exit, label %cont11

i17:                                              ; preds = %cont11
  %r13.v = load i64, ptr %r13, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head12, ptr %r12, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i18:                                              ; preds = %cont15
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %r15, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r12.v16 = load i64, ptr %r12, align 8
  store i64 %r12.v16, ptr %r16, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %mulo = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r15.v, i64 %r16.v)
  %prod = extractvalue { i64, i1 } %mulo, 0
  %ovf = extractvalue { i64, i1 } %mulo, 1
  %smul = select i1 %ovf, i64 -1, i64 %prod
  store i64 %smul, ptr %rr, align 8
  br label %i21

i21:                                              ; preds = %i20
  br label %i32

i22:                                              ; preds = %i14
  %r7.v17 = load i64, ptr %r7, align 8
  store i64 %r7.v17, ptr %r18, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r18.v = load i64, ptr %r18, align 8
  %tail18 = call i64 @rt_tail(ptr %0, i64 %r18.v)
  store i64 %tail18, ptr %r17, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i24:                                              ; preds = %cont21
  %r17.v = load i64, ptr %r17, align 8
  store i64 %r17.v, ptr %r20, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r20.v = load i64, ptr %r20, align 8
  %head22 = call i64 @rt_head(ptr %0, i64 %r20.v)
  store i64 %head22, ptr %r19, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i26:                                              ; preds = %cont25
  %r17.v26 = load i64, ptr %r17, align 8
  store i64 %r17.v26, ptr %r23, align 8
  br label %i27

i27:                                              ; preds = %i26
  %r23.v = load i64, ptr %r23, align 8
  %tail27 = call i64 @rt_tail(ptr %0, i64 %r23.v)
  store i64 %tail27, ptr %r22, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i28:                                              ; preds = %cont30
  %r22.v = load i64, ptr %r22, align 8
  %head31 = call i64 @rt_head(ptr %0, i64 %r22.v)
  store i64 %head31, ptr %r21, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i29:                                              ; preds = %cont34
  %r19.v = load i64, ptr %r19, align 8
  store i64 %r19.v, ptr %r24, align 8
  br label %i30

i30:                                              ; preds = %i29
  %r21.v = load i64, ptr %r21, align 8
  store i64 %r21.v, ptr %r25, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r24.v = load i64, ptr %r24, align 8
  %r25.v = load i64, ptr %r25, align 8
  %mulo35 = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r24.v, i64 %r25.v)
  %prod36 = extractvalue { i64, i1 } %mulo35, 0
  %ovf37 = extractvalue { i64, i1 } %mulo35, 1
  %smul38 = select i1 %ovf37, i64 -1, i64 %prod36
  store i64 %smul38, ptr %rr, align 8
  br label %i32

i32:                                              ; preds = %i31, %i21
  br label %i35

i33:                                              ; preds = %i7
  store i64 0, ptr %r26, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r26.v = load i64, ptr %r26, align 8
  %head39 = call i64 @rt_head(ptr %0, i64 %r26.v)
  store i64 %head39, ptr %rr, align 8
  %guard40 = call i64 @rt_faulted(ptr %0)
  %trip41 = icmp ne i64 %guard40, 0
  br i1 %trip41, label %exit, label %cont42

i35:                                              ; preds = %cont42, %i32
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i34, %i28, %i27, %i25, %i23, %i17, %i16, %i11, %i4
  ret i64 0

cont:                                             ; preds = %i4
  br label %i5

cont4:                                            ; preds = %i11
  br label %i12

cont11:                                           ; preds = %i16
  br label %i17

cont15:                                           ; preds = %i17
  br label %i18

cont21:                                           ; preds = %i23
  br label %i24

cont25:                                           ; preds = %i25
  br label %i26

cont30:                                           ; preds = %i27
  br label %i28

cont34:                                           ; preds = %i28
  br label %i29

cont42:                                           ; preds = %i34
  br label %i35
}

define private i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i37

i37:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i38

i38:                                              ; preds = %i37
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i40

i40:                                              ; preds = %i39
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i44, label %i42

i42:                                              ; preds = %i41
  store i64 0, ptr %rr, align 8
  br label %i43

i43:                                              ; preds = %i42
  br label %i59

i44:                                              ; preds = %i41
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i45

i45:                                              ; preds = %i44
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i47:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i49

i49:                                              ; preds = %i48
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i50:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r0.v7 = load i64, ptr %r0, align 8
  store i64 %r0.v7, ptr %r11, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r11.v = load i64, ptr %r11, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r11.v)
  store i64 %tail, ptr %r9, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i53:                                              ; preds = %cont10
  %r1.v11 = load i64, ptr %r1, align 8
  store i64 %r1.v11, ptr %r10, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i56

i56:                                              ; preds = %i55
  %guard12 = call i64 @rt_enter(ptr %0)
  %trip13 = icmp ne i64 %guard12, 0
  br i1 %trip13, label %exit, label %cont14

i57:                                              ; preds = %cont14
  %rr.v18 = load i64, ptr %rr, align 8
  store i64 %rr.v18, ptr %r8, align 8
  br label %i58

i58:                                              ; preds = %i57
  %r4.v = load i64, ptr %r4, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r8.v)
  store i64 %cons, ptr %rr, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i59:                                              ; preds = %cont21, %i43
  %rr.v22 = load i64, ptr %rr, align 8
  ret i64 %rr.v22

exit:                                             ; preds = %i58, %i56, %i52, %i49, %i46
  ret i64 0

cont:                                             ; preds = %i46
  br label %i47

cont4:                                            ; preds = %i49
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.0"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i50

cont10:                                           ; preds = %i52
  br label %i53

cont14:                                           ; preds = %i56
  %a0.v15 = load i64, ptr %a0, align 8
  %a1.v16 = load i64, ptr %a1, align 8
  %call17 = call i64 @"$list_map.6"(ptr %0, i64 %a0.v15, i64 %a1.v16)
  store i64 %call17, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i57

cont21:                                           ; preds = %i58
  br label %i59
}

define private i64 @"$list_nat_sum.10"(ptr %0, i64 %1) {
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
  br label %i61

i61:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r2.v = load i64, ptr %r2, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r2.v)
  store i64 %isempty, ptr %r1, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r1.v = load i64, ptr %r1, align 8
  %jz = icmp eq i64 %r1.v, 0
  br i1 %jz, label %i67, label %i65

i65:                                              ; preds = %i64
  store i64 0, ptr %rr, align 8
  br label %i66

i66:                                              ; preds = %i65
  br label %i75

i67:                                              ; preds = %i64
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r4, align 8
  br label %i68

i68:                                              ; preds = %i67
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i69:                                              ; preds = %cont
  %r0.v2 = load i64, ptr %r0, align 8
  store i64 %r0.v2, ptr %r7, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i71:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i72

i72:                                              ; preds = %i71
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i73:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r5, align 8
  br label %i74

i74:                                              ; preds = %i73
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r3.v, i64 %r5.v)
  store i64 %sadd, ptr %rr, align 8
  br label %i75

i75:                                              ; preds = %i74, %i66
  %rr.v10 = load i64, ptr %rr, align 8
  ret i64 %rr.v10

exit:                                             ; preds = %i72, %i70, %i68
  ret i64 0

cont:                                             ; preds = %i68
  br label %i69

cont5:                                            ; preds = %i70
  br label %i71

cont8:                                            ; preds = %i72
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_nat_sum.10"(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i73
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i36

i36:                                              ; preds = %i0
  br label %i60

i60:                                              ; preds = %i36
  br label %i76

i76:                                              ; preds = %i60
  store i64 0, ptr %r4, align 8
  br label %i77

i77:                                              ; preds = %i76
  store i64 3, ptr %r6, align 8
  br label %i78

i78:                                              ; preds = %i77
  store i64 0, ptr %r7, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons, ptr %r5, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i80:                                              ; preds = %cont
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons1, ptr %r3, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i81:                                              ; preds = %cont4
  store i64 1, ptr %r10, align 8
  br label %i82

i82:                                              ; preds = %i81
  store i64 2, ptr %r12, align 8
  br label %i83

i83:                                              ; preds = %i82
  store i64 5, ptr %r14, align 8
  br label %i84

i84:                                              ; preds = %i83
  store i64 0, ptr %r15, align 8
  br label %i85

i85:                                              ; preds = %i84
  %r14.v = load i64, ptr %r14, align 8
  %r15.v = load i64, ptr %r15, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r15.v)
  store i64 %cons5, ptr %r13, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i86:                                              ; preds = %cont8
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons9, ptr %r11, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i87:                                              ; preds = %cont12
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons13, ptr %r9, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i88:                                              ; preds = %cont16
  store i64 0, ptr %r16, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r9.v = load i64, ptr %r9, align 8
  %r16.v = load i64, ptr %r16, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r16.v)
  store i64 %cons17, ptr %r8, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i90:                                              ; preds = %cont20
  %r3.v = load i64, ptr %r3, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons21 = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r8.v)
  store i64 %cons21, ptr %r1, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i91:                                              ; preds = %cont24
  store i64 0, ptr %r17, align 8
  br label %i92

i92:                                              ; preds = %i91
  store i64 0, ptr %r18, align 8
  br label %i93

i93:                                              ; preds = %i92
  %r17.v = load i64, ptr %r17, align 8
  %r18.v = load i64, ptr %r18, align 8
  %cons25 = call i64 @rt_cons(ptr %0, i64 %r17.v, i64 %r18.v)
  store i64 %cons25, ptr %r2, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i94:                                              ; preds = %cont28
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i95

i95:                                              ; preds = %i94
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a1, align 8
  br label %i96

i96:                                              ; preds = %i95
  %guard29 = call i64 @rt_enter(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i97:                                              ; preds = %cont31
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i98

i98:                                              ; preds = %i97
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i99

i99:                                              ; preds = %i98
  %guard32 = call i64 @rt_enter(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i100:                                             ; preds = %cont34
  %rr.v37 = load i64, ptr %rr, align 8
  ret i64 %rr.v37

exit:                                             ; preds = %i99, %i96, %i93, %i90, %i89, %i87, %i86, %i85, %i80, %i79
  ret i64 0

cont:                                             ; preds = %i79
  br label %i80

cont4:                                            ; preds = %i80
  br label %i81

cont8:                                            ; preds = %i85
  br label %i86

cont12:                                           ; preds = %i86
  br label %i87

cont16:                                           ; preds = %i87
  br label %i88

cont20:                                           ; preds = %i89
  br label %i90

cont24:                                           ; preds = %i90
  br label %i91

cont28:                                           ; preds = %i93
  br label %i94

cont31:                                           ; preds = %i96
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_map.6"(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i97

cont34:                                           ; preds = %i99
  %a0.v35 = load i64, ptr %a0, align 8
  %call36 = call i64 @"$list_nat_sum.10"(ptr %0, i64 %a0.v35)
  store i64 %call36, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i100
}

; Function Attrs: optsize
define private i64 @"$apply1.0"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i5:                                               ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i33, label %i8

i8:                                               ; preds = %i7
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r10, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r10.v = load i64, ptr %r10, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r10.v)
  store i64 %head1, ptr %r9, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  store i64 0, ptr %r11, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r9.v = load i64, ptr %r9, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cmp5 = icmp eq i64 %r9.v, %r11.v
  %cmpw6 = zext i1 %cmp5 to i64
  store i64 %cmpw6, ptr %r8, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r8.v = load i64, ptr %r8, align 8
  %jz7 = icmp eq i64 %r8.v, 0
  br i1 %jz7, label %i22, label %i15

i15:                                              ; preds = %i14
  %r7.v8 = load i64, ptr %r7, align 8
  store i64 %r7.v8, ptr %r14, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r13, align 8
  %guard9 = call i64 @rt_faulted(ptr %0)
  %trip10 = icmp ne i64 %guard9, 0
  br i1 %trip10, label %exit, label %cont11

i17:                                              ; preds = %cont11
  %r13.v = load i64, ptr %r13, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head12, ptr %r12, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i18:                                              ; preds = %cont15
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %r15, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r12.v16 = load i64, ptr %r12, align 8
  store i64 %r12.v16, ptr %r16, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %mulo = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r15.v, i64 %r16.v)
  %prod = extractvalue { i64, i1 } %mulo, 0
  %ovf = extractvalue { i64, i1 } %mulo, 1
  %smul = select i1 %ovf, i64 -1, i64 %prod
  store i64 %smul, ptr %rr, align 8
  br label %i21

i21:                                              ; preds = %i20
  br label %i32

i22:                                              ; preds = %i14
  %r7.v17 = load i64, ptr %r7, align 8
  store i64 %r7.v17, ptr %r18, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r18.v = load i64, ptr %r18, align 8
  %tail18 = call i64 @rt_tail(ptr %0, i64 %r18.v)
  store i64 %tail18, ptr %r17, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i24:                                              ; preds = %cont21
  %r17.v = load i64, ptr %r17, align 8
  store i64 %r17.v, ptr %r20, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r20.v = load i64, ptr %r20, align 8
  %head22 = call i64 @rt_head(ptr %0, i64 %r20.v)
  store i64 %head22, ptr %r19, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i26:                                              ; preds = %cont25
  %r17.v26 = load i64, ptr %r17, align 8
  store i64 %r17.v26, ptr %r23, align 8
  br label %i27

i27:                                              ; preds = %i26
  %r23.v = load i64, ptr %r23, align 8
  %tail27 = call i64 @rt_tail(ptr %0, i64 %r23.v)
  store i64 %tail27, ptr %r22, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i28:                                              ; preds = %cont30
  %r22.v = load i64, ptr %r22, align 8
  %head31 = call i64 @rt_head(ptr %0, i64 %r22.v)
  store i64 %head31, ptr %r21, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i29:                                              ; preds = %cont34
  %r19.v = load i64, ptr %r19, align 8
  store i64 %r19.v, ptr %r24, align 8
  br label %i30

i30:                                              ; preds = %i29
  %r21.v = load i64, ptr %r21, align 8
  store i64 %r21.v, ptr %r25, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r24.v = load i64, ptr %r24, align 8
  %r25.v = load i64, ptr %r25, align 8
  %mulo35 = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r24.v, i64 %r25.v)
  %prod36 = extractvalue { i64, i1 } %mulo35, 0
  %ovf37 = extractvalue { i64, i1 } %mulo35, 1
  %smul38 = select i1 %ovf37, i64 -1, i64 %prod36
  store i64 %smul38, ptr %rr, align 8
  br label %i32

i32:                                              ; preds = %i31, %i21
  br label %i35

i33:                                              ; preds = %i7
  store i64 0, ptr %r26, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r26.v = load i64, ptr %r26, align 8
  %head39 = call i64 @rt_head(ptr %0, i64 %r26.v)
  store i64 %head39, ptr %rr, align 8
  %guard40 = call i64 @rt_faulted(ptr %0)
  %trip41 = icmp ne i64 %guard40, 0
  br i1 %trip41, label %exit, label %cont42

i35:                                              ; preds = %cont42, %i32
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i34, %i28, %i27, %i25, %i23, %i17, %i16, %i11, %i4
  ret i64 0

cont:                                             ; preds = %i4
  br label %i5

cont4:                                            ; preds = %i11
  br label %i12

cont11:                                           ; preds = %i16
  br label %i17

cont15:                                           ; preds = %i17
  br label %i18

cont21:                                           ; preds = %i23
  br label %i24

cont25:                                           ; preds = %i25
  br label %i26

cont30:                                           ; preds = %i27
  br label %i28

cont34:                                           ; preds = %i28
  br label %i29

cont42:                                           ; preds = %i34
  br label %i35
}

; Function Attrs: optsize
define private i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i37

i37:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i38

i38:                                              ; preds = %i37
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i40

i40:                                              ; preds = %i39
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i44, label %i42

i42:                                              ; preds = %i41
  store i64 0, ptr %rr, align 8
  br label %i43

i43:                                              ; preds = %i42
  br label %i59

i44:                                              ; preds = %i41
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i45

i45:                                              ; preds = %i44
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i47:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i49

i49:                                              ; preds = %i48
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i50:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r0.v7 = load i64, ptr %r0, align 8
  store i64 %r0.v7, ptr %r11, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r11.v = load i64, ptr %r11, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r11.v)
  store i64 %tail, ptr %r9, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i53:                                              ; preds = %cont10
  %r1.v11 = load i64, ptr %r1, align 8
  store i64 %r1.v11, ptr %r10, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i56

i56:                                              ; preds = %i55
  %guard12 = call i64 @rt_enter(ptr %0)
  %trip13 = icmp ne i64 %guard12, 0
  br i1 %trip13, label %exit, label %cont14

i57:                                              ; preds = %cont14
  %rr.v18 = load i64, ptr %rr, align 8
  store i64 %rr.v18, ptr %r8, align 8
  br label %i58

i58:                                              ; preds = %i57
  %r4.v = load i64, ptr %r4, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r8.v)
  store i64 %cons, ptr %rr, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i59:                                              ; preds = %cont21, %i43
  %rr.v22 = load i64, ptr %rr, align 8
  ret i64 %rr.v22

exit:                                             ; preds = %i58, %i56, %i52, %i49, %i46
  ret i64 0

cont:                                             ; preds = %i46
  br label %i47

cont4:                                            ; preds = %i49
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.0"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i50

cont10:                                           ; preds = %i52
  br label %i53

cont14:                                           ; preds = %i56
  %a0.v15 = load i64, ptr %a0, align 8
  %a1.v16 = load i64, ptr %a1, align 8
  %call17 = call i64 @"$list_map.6"(ptr %0, i64 %a0.v15, i64 %a1.v16)
  store i64 %call17, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i57

cont21:                                           ; preds = %i58
  br label %i59
}

; Function Attrs: optsize
define private i64 @"$list_nat_sum.10"(ptr %0, i64 %1) #1 {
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
  br label %i61

i61:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r2.v = load i64, ptr %r2, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r2.v)
  store i64 %isempty, ptr %r1, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r1.v = load i64, ptr %r1, align 8
  %jz = icmp eq i64 %r1.v, 0
  br i1 %jz, label %i67, label %i65

i65:                                              ; preds = %i64
  store i64 0, ptr %rr, align 8
  br label %i66

i66:                                              ; preds = %i65
  br label %i75

i67:                                              ; preds = %i64
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r4, align 8
  br label %i68

i68:                                              ; preds = %i67
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i69:                                              ; preds = %cont
  %r0.v2 = load i64, ptr %r0, align 8
  store i64 %r0.v2, ptr %r7, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i71:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i72

i72:                                              ; preds = %i71
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i73:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r5, align 8
  br label %i74

i74:                                              ; preds = %i73
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r3.v, i64 %r5.v)
  store i64 %sadd, ptr %rr, align 8
  br label %i75

i75:                                              ; preds = %i74, %i66
  %rr.v10 = load i64, ptr %rr, align 8
  ret i64 %rr.v10

exit:                                             ; preds = %i72, %i70, %i68
  ret i64 0

cont:                                             ; preds = %i68
  br label %i69

cont5:                                            ; preds = %i70
  br label %i71

cont8:                                            ; preds = %i72
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_nat_sum.10"(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i73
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i36

i36:                                              ; preds = %i0
  br label %i60

i60:                                              ; preds = %i36
  br label %i76

i76:                                              ; preds = %i60
  store i64 0, ptr %r4, align 8
  br label %i77

i77:                                              ; preds = %i76
  store i64 3, ptr %r6, align 8
  br label %i78

i78:                                              ; preds = %i77
  store i64 0, ptr %r7, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons, ptr %r5, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i80:                                              ; preds = %cont
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons1, ptr %r3, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i81:                                              ; preds = %cont4
  store i64 1, ptr %r10, align 8
  br label %i82

i82:                                              ; preds = %i81
  store i64 2, ptr %r12, align 8
  br label %i83

i83:                                              ; preds = %i82
  store i64 5, ptr %r14, align 8
  br label %i84

i84:                                              ; preds = %i83
  store i64 0, ptr %r15, align 8
  br label %i85

i85:                                              ; preds = %i84
  %r14.v = load i64, ptr %r14, align 8
  %r15.v = load i64, ptr %r15, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r15.v)
  store i64 %cons5, ptr %r13, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i86:                                              ; preds = %cont8
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons9, ptr %r11, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i87:                                              ; preds = %cont12
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons13, ptr %r9, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i88:                                              ; preds = %cont16
  store i64 0, ptr %r16, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r9.v = load i64, ptr %r9, align 8
  %r16.v = load i64, ptr %r16, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r9.v, i64 %r16.v)
  store i64 %cons17, ptr %r8, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i90:                                              ; preds = %cont20
  %r3.v = load i64, ptr %r3, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons21 = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r8.v)
  store i64 %cons21, ptr %r1, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i91:                                              ; preds = %cont24
  store i64 0, ptr %r17, align 8
  br label %i92

i92:                                              ; preds = %i91
  store i64 0, ptr %r18, align 8
  br label %i93

i93:                                              ; preds = %i92
  %r17.v = load i64, ptr %r17, align 8
  %r18.v = load i64, ptr %r18, align 8
  %cons25 = call i64 @rt_cons(ptr %0, i64 %r17.v, i64 %r18.v)
  store i64 %cons25, ptr %r2, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i94:                                              ; preds = %cont28
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i95

i95:                                              ; preds = %i94
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %a1, align 8
  br label %i96

i96:                                              ; preds = %i95
  %guard29 = call i64 @rt_enter(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i97:                                              ; preds = %cont31
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i98

i98:                                              ; preds = %i97
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i99

i99:                                              ; preds = %i98
  %guard32 = call i64 @rt_enter(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i100:                                             ; preds = %cont34
  %rr.v37 = load i64, ptr %rr, align 8
  ret i64 %rr.v37

exit:                                             ; preds = %i99, %i96, %i93, %i90, %i89, %i87, %i86, %i85, %i80, %i79
  ret i64 0

cont:                                             ; preds = %i79
  br label %i80

cont4:                                            ; preds = %i80
  br label %i81

cont8:                                            ; preds = %i85
  br label %i86

cont12:                                           ; preds = %i86
  br label %i87

cont16:                                           ; preds = %i87
  br label %i88

cont20:                                           ; preds = %i89
  br label %i90

cont24:                                           ; preds = %i90
  br label %i91

cont28:                                           ; preds = %i93
  br label %i94

cont31:                                           ; preds = %i96
  %a0.v = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_map.6"(ptr %0, i64 %a0.v, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i97

cont34:                                           ; preds = %i99
  %a0.v35 = load i64, ptr %a0, align 8
  %call36 = call i64 @"$list_nat_sum.10"(ptr %0, i64 %a0.v35)
  store i64 %call36, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i100
}

; Function Attrs: minsize optsize
define private i64 @"$apply1.0"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i1

i1:                                               ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i2

i2:                                               ; preds = %i1
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i3

i3:                                               ; preds = %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i5:                                               ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i33, label %i8

i8:                                               ; preds = %i7
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i9

i9:                                               ; preds = %i8
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r10, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r10.v = load i64, ptr %r10, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r10.v)
  store i64 %head1, ptr %r9, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  store i64 0, ptr %r11, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r9.v = load i64, ptr %r9, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cmp5 = icmp eq i64 %r9.v, %r11.v
  %cmpw6 = zext i1 %cmp5 to i64
  store i64 %cmpw6, ptr %r8, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r8.v = load i64, ptr %r8, align 8
  %jz7 = icmp eq i64 %r8.v, 0
  br i1 %jz7, label %i22, label %i15

i15:                                              ; preds = %i14
  %r7.v8 = load i64, ptr %r7, align 8
  store i64 %r7.v8, ptr %r14, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r13, align 8
  %guard9 = call i64 @rt_faulted(ptr %0)
  %trip10 = icmp ne i64 %guard9, 0
  br i1 %trip10, label %exit, label %cont11

i17:                                              ; preds = %cont11
  %r13.v = load i64, ptr %r13, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head12, ptr %r12, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i18:                                              ; preds = %cont15
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %r15, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r12.v16 = load i64, ptr %r12, align 8
  store i64 %r12.v16, ptr %r16, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %mulo = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r15.v, i64 %r16.v)
  %prod = extractvalue { i64, i1 } %mulo, 0
  %ovf = extractvalue { i64, i1 } %mulo, 1
  %smul = select i1 %ovf, i64 -1, i64 %prod
  store i64 %smul, ptr %rr, align 8
  br label %i21

i21:                                              ; preds = %i20
  br label %i32

i22:                                              ; preds = %i14
  %r7.v17 = load i64, ptr %r7, align 8
  store i64 %r7.v17, ptr %r18, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r18.v = load i64, ptr %r18, align 8
  %tail18 = call i64 @rt_tail(ptr %0, i64 %r18.v)
  store i64 %tail18, ptr %r17, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i24:                                              ; preds = %cont21
  %r17.v = load i64, ptr %r17, align 8
  store i64 %r17.v, ptr %r20, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r20.v = load i64, ptr %r20, align 8
  %head22 = call i64 @rt_head(ptr %0, i64 %r20.v)
  store i64 %head22, ptr %r19, align 8
  %guard23 = call i64 @rt_faulted(ptr %0)
  %trip24 = icmp ne i64 %guard23, 0
  br i1 %trip24, label %exit, label %cont25

i26:                                              ; preds = %cont25
  %r17.v26 = load i64, ptr %r17, align 8
  store i64 %r17.v26, ptr %r23, align 8
  br label %i27

i27:                                              ; preds = %i26
  %r23.v = load i64, ptr %r23, align 8
  %tail27 = call i64 @rt_tail(ptr %0, i64 %r23.v)
  store i64 %tail27, ptr %r22, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i28:                                              ; preds = %cont30
  %r22.v = load i64, ptr %r22, align 8
  %head31 = call i64 @rt_head(ptr %0, i64 %r22.v)
  store i64 %head31, ptr %r21, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i29:                                              ; preds = %cont34
  %r19.v = load i64, ptr %r19, align 8
  store i64 %r19.v, ptr %r24, align 8
  br label %i30

i30:                                              ; preds = %i29
  %r21.v = load i64, ptr %r21, align 8
  store i64 %r21.v, ptr %r25, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r24.v = load i64, ptr %r24, align 8
  %r25.v = load i64, ptr %r25, align 8
  %mulo35 = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r24.v, i64 %r25.v)
  %prod36 = extractvalue { i64, i1 } %mulo35, 0
  %ovf37 = extractvalue { i64, i1 } %mulo35, 1
  %smul38 = select i1 %ovf37, i64 -1, i64 %prod36
  store i64 %smul38, ptr %rr, align 8
  br label %i32

i32:                                              ; preds = %i31, %i21
  br label %i35

i33:                                              ; preds = %i7
  store i64 0, ptr %r26, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r26.v = load i64, ptr %r26, align 8
  %head39 = call i64 @rt_head(ptr %0, i64 %r26.v)
  store i64 %head39, ptr %rr, align 8
  %guard40 = call i64 @rt_faulted(ptr %0)
  %trip41 = icmp ne i64 %guard40, 0
  br i1 %trip41, label %exit, label %cont42

i35:                                              ; preds = %cont42, %i32
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i34, %i28, %i27, %i25, %i23, %i17, %i16, %i11, %i4
  ret i64 0

cont:                                             ; preds = %i4
  br label %i5

cont4:                                            ; preds = %i11
  br label %i12

cont11:                                           ; preds = %i16
  br label %i17

cont15:                                           ; preds = %i17
  br label %i18

cont21:                                           ; preds = %i23
  br label %i24

cont25:                                           ; preds = %i25
  br label %i26

cont30:                                           ; preds = %i27
  br label %i28

cont34:                                           ; preds = %i28
  br label %i29

cont42:                                           ; preds = %i34
  br label %i35
}

; Function Attrs: minsize optsize
define private i64 @"$list_map.6"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i37

i37:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i38

i38:                                              ; preds = %i37
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i40

i40:                                              ; preds = %i39
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i44, label %i42

i42:                                              ; preds = %i41
  store i64 0, ptr %rr, align 8
  br label %i43

i43:                                              ; preds = %i42
  br label %i59

i44:                                              ; preds = %i41
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i45

i45:                                              ; preds = %i44
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i46

i46:                                              ; preds = %i45
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i47:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i49

i49:                                              ; preds = %i48
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i50:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r0.v7 = load i64, ptr %r0, align 8
  store i64 %r0.v7, ptr %r11, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r11.v = load i64, ptr %r11, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r11.v)
  store i64 %tail, ptr %r9, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i53:                                              ; preds = %cont10
  %r1.v11 = load i64, ptr %r1, align 8
  store i64 %r1.v11, ptr %r10, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i56

i56:                                              ; preds = %i55
  %guard12 = call i64 @rt_enter(ptr %0)
  %trip13 = icmp ne i64 %guard12, 0
  br i1 %trip13, label %exit, label %cont14

i57:                                              ; preds = %cont14
  %rr.v18 = load i64, ptr %rr, align 8
  store i64 %rr.v18, ptr %r8, align 8
  br label %i58

i58:                                              ; preds = %i57
  %r4.v = load i64, ptr %r4, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r8.v)
  store i64 %cons, ptr %rr, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i59:                                              ; preds = %cont21, %i43
  %rr.v22 = load i64, ptr %rr, align 8
  ret i64 %rr.v22

exit:                                             ; preds = %i58, %i56, %i52, %i49, %i46
  ret i64 0

cont:                                             ; preds = %i46
  br label %i47

cont4:                                            ; preds = %i49
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.0"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i50

cont10:                                           ; preds = %i52
  br label %i53

cont14:                                           ; preds = %i56
  %a0.v15 = load i64, ptr %a0, align 8
  %a1.v16 = load i64, ptr %a1, align 8
  %call17 = call i64 @"$list_map.6"(ptr %0, i64 %a0.v15, i64 %a1.v16)
  store i64 %call17, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i57

cont21:                                           ; preds = %i58
  br label %i59
}

; Function Attrs: minsize optsize
define private i64 @"$list_nat_sum.10"(ptr %0, i64 %1) #1 {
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
  br label %i61

i61:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r2.v = load i64, ptr %r2, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r2.v)
  store i64 %isempty, ptr %r1, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r1.v = load i64, ptr %r1, align 8
  %jz = icmp eq i64 %r1.v, 0
  br i1 %jz, label %i67, label %i65

i65:                                              ; preds = %i64
  store i64 0, ptr %rr, align 8
  br label %i66

i66:                                              ; preds = %i65
  br label %i75

i67:                                              ; preds = %i64
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r4, align 8
  br label %i68

i68:                                              ; preds = %i67
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i69:                                              ; preds = %cont
  %r0.v2 = load i64, ptr %r0, align 8
  store i64 %r0.v2, ptr %r7, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard3 = call i64 @rt_faulted(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i71:                                              ; preds = %cont5
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i72

i72:                                              ; preds = %i71
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i73:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r5, align 8
  br label %i74

i74:                                              ; preds = %i73
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r3.v, i64 %r5.v)
  store i64 %sadd, ptr %rr, align 8
  br label %i75

i75:                                              ; preds = %i74, %i66
  %rr.v10 = load i64, ptr %rr, align 8
  ret i64 %rr.v10

exit:                                             ; preds = %i72, %i70, %i68
  ret i64 0

cont:                                             ; preds = %i68
  br label %i69

cont5:                                            ; preds = %i70
  br label %i71

cont8:                                            ; preds = %i72
  %a0.v9 = load i64, ptr %a0, align 8
  %call = call i64 @"$list_nat_sum.10"(ptr %0, i64 %a0.v9)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i73
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
