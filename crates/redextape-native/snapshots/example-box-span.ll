;; example-box-span
;; source:
;;   struct Point {
;;       x: Int,
;;       y: Int,
;;   }
;;
;;   fn span(pts: List<Point>) -> Int {
;;       let mut lo = head(pts).x;
;;       let mut hi = lo;
;;       for p in pts.skip(1) {
;;           lo = if p.x < lo {
;;               p.x
;;           } else {
;;               lo
;;           };
;;           hi = if p.x > hi {
;;               p.x
;;           } else {
;;               hi
;;           };
;;       }
;;       hi - lo
;;   }
;;
;;   span([Point { x: 5, y: 1 }, Point { x: 2, y: 4 }, Point { x: 9, y: 3 }])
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
  br label %i30

i30:                                              ; preds = %i0
  br label %i79

i79:                                              ; preds = %i30
  store i64 5, ptr %r2, align 8
  br label %i80

i80:                                              ; preds = %i79
  store i64 1, ptr %r4, align 8
  br label %i81

i81:                                              ; preds = %i80
  store i64 0, ptr %r5, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i83:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i84:                                              ; preds = %cont4
  store i64 2, ptr %r8, align 8
  br label %i85

i85:                                              ; preds = %i84
  store i64 4, ptr %r10, align 8
  br label %i86

i86:                                              ; preds = %i85
  store i64 0, ptr %r11, align 8
  br label %i87

i87:                                              ; preds = %i86
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons5, ptr %r9, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i88:                                              ; preds = %cont8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons9, ptr %r7, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i89:                                              ; preds = %cont12
  store i64 9, ptr %r14, align 8
  br label %i90

i90:                                              ; preds = %i89
  store i64 3, ptr %r16, align 8
  br label %i91

i91:                                              ; preds = %i90
  store i64 0, ptr %r17, align 8
  br label %i92

i92:                                              ; preds = %i91
  %r16.v = load i64, ptr %r16, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r16.v, i64 %r17.v)
  store i64 %cons13, ptr %r15, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i93:                                              ; preds = %cont16
  %r14.v = load i64, ptr %r14, align 8
  %r15.v = load i64, ptr %r15, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r15.v)
  store i64 %cons17, ptr %r13, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i94:                                              ; preds = %cont20
  store i64 0, ptr %r18, align 8
  br label %i95

i95:                                              ; preds = %i94
  %r13.v = load i64, ptr %r13, align 8
  %r18.v = load i64, ptr %r18, align 8
  %cons21 = call i64 @rt_cons(ptr %0, i64 %r13.v, i64 %r18.v)
  store i64 %cons21, ptr %r12, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i96:                                              ; preds = %cont24
  %r7.v = load i64, ptr %r7, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons25 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r12.v)
  store i64 %cons25, ptr %r6, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i97:                                              ; preds = %cont28
  %r1.v = load i64, ptr %r1, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons29 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r6.v)
  store i64 %cons29, ptr %r0, align 8
  %guard30 = call i64 @rt_faulted(ptr %0)
  %trip31 = icmp ne i64 %guard30, 0
  br i1 %trip31, label %exit, label %cont32

i98:                                              ; preds = %cont32
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i99

i99:                                              ; preds = %i98
  %guard33 = call i64 @rt_enter(ptr %0)
  %trip34 = icmp ne i64 %guard33, 0
  br i1 %trip34, label %exit, label %cont35

i100:                                             ; preds = %cont35
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i99, %i97, %i96, %i95, %i93, %i92, %i88, %i87, %i83, %i82
  ret i64 0

cont:                                             ; preds = %i82
  br label %i83

cont4:                                            ; preds = %i83
  br label %i84

cont8:                                            ; preds = %i87
  br label %i88

cont12:                                           ; preds = %i88
  br label %i89

cont16:                                           ; preds = %i92
  br label %i93

cont20:                                           ; preds = %i93
  br label %i94

cont24:                                           ; preds = %i95
  br label %i96

cont28:                                           ; preds = %i96
  br label %i97

cont32:                                           ; preds = %i97
  br label %i98

cont35:                                           ; preds = %i99
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @span.8(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i100
}

define private i64 @"$list_skip.0"(ptr %0, i64 %1, i64 %2) {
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
  store i64 %r0.v, ptr %r2, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i5

i5:                                               ; preds = %cont7, %i4
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %r7, align 8
  br label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %r8, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cmp = icmp ugt i64 %r7.v, %r8.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r6, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i16, label %i9

i9:                                               ; preds = %i8
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r10, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r10.v = load i64, ptr %r10, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r10.v)
  store i64 %isempty, ptr %r9, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r9.v = load i64, ptr %r9, align 8
  %jz1 = icmp eq i64 %r9.v, 0
  br i1 %jz1, label %i14, label %i12

i12:                                              ; preds = %i11
  store i64 0, ptr %r5, align 8
  br label %i13

i13:                                              ; preds = %i12
  br label %i15

i14:                                              ; preds = %i11
  store i64 1, ptr %r5, align 8
  br label %i15

i15:                                              ; preds = %i14, %i13
  br label %i17

i16:                                              ; preds = %i8
  store i64 0, ptr %r5, align 8
  br label %i17

i17:                                              ; preds = %i16, %i15
  %r5.v = load i64, ptr %r5, align 8
  %jz2 = icmp eq i64 %r5.v, 0
  br i1 %jz2, label %i27, label %i18

i18:                                              ; preds = %i17
  %r2.v3 = load i64, ptr %r2, align 8
  store i64 %r2.v3, ptr %r13, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r13.v = load i64, ptr %r13, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r13.v)
  store i64 %tail, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i20:                                              ; preds = %cont
  store i64 0, ptr %r12, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r3.v4 = load i64, ptr %r3, align 8
  store i64 %r3.v4, ptr %r15, align 8
  br label %i22

i22:                                              ; preds = %i21
  store i64 1, ptr %r16, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %ssub = call i64 @llvm.usub.sat.i64(i64 %r15.v, i64 %r16.v)
  store i64 %ssub, ptr %r3, align 8
  br label %i24

i24:                                              ; preds = %i23
  store i64 0, ptr %r14, align 8
  br label %i25

i25:                                              ; preds = %i24
  store i64 0, ptr %r11, align 8
  br label %i26

i26:                                              ; preds = %i25
  %guard5 = call i64 @rt_tick(ptr %0)
  %trip6 = icmp ne i64 %guard5, 0
  br i1 %trip6, label %exit, label %cont7

i27:                                              ; preds = %i17
  store i64 0, ptr %r4, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r2.v8 = load i64, ptr %r2, align 8
  store i64 %r2.v8, ptr %rr, align 8
  br label %i29

i29:                                              ; preds = %i28
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i26, %i19
  ret i64 0

cont:                                             ; preds = %i19
  br label %i20

cont7:                                            ; preds = %i26
  br label %i5
}

define private i64 @span.8(ptr %0, i64 %1) {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i31

i31:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i33

i33:                                              ; preds = %i32
  %r3.v = load i64, ptr %r3, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r3.v)
  store i64 %head, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i34:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r2.v)
  store i64 %head1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i35:                                              ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r4, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r7, align 8
  br label %i37

i37:                                              ; preds = %i36
  store i64 1, ptr %r8, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %a0, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %a1, align 8
  br label %i40

i40:                                              ; preds = %i39
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i41:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r6, align 8
  br label %i42

i42:                                              ; preds = %cont46, %i41
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r11, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r11.v = load i64, ptr %r11, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r11.v)
  store i64 %isempty, ptr %r10, align 8
  br label %i44

i44:                                              ; preds = %i43
  %r10.v = load i64, ptr %r10, align 8
  %jz = icmp eq i64 %r10.v, 0
  br i1 %jz, label %i47, label %i45

i45:                                              ; preds = %i44
  store i64 0, ptr %r9, align 8
  br label %i46

i46:                                              ; preds = %i45
  br label %i48

i47:                                              ; preds = %i44
  store i64 1, ptr %r9, align 8
  br label %i48

i48:                                              ; preds = %i47, %i46
  %r9.v = load i64, ptr %r9, align 8
  %jz10 = icmp eq i64 %r9.v, 0
  br i1 %jz10, label %i74, label %i49

i49:                                              ; preds = %i48
  %r6.v11 = load i64, ptr %r6, align 8
  store i64 %r6.v11, ptr %r14, align 8
  br label %i50

i50:                                              ; preds = %i49
  %r14.v = load i64, ptr %r14, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r14.v)
  store i64 %head12, ptr %r13, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i51:                                              ; preds = %cont15
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %r19, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r19.v = load i64, ptr %r19, align 8
  %head16 = call i64 @rt_head(ptr %0, i64 %r19.v)
  store i64 %head16, ptr %r18, align 8
  %guard17 = call i64 @rt_faulted(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i53:                                              ; preds = %cont19
  %r1.v20 = load i64, ptr %r1, align 8
  store i64 %r1.v20, ptr %r20, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r18.v = load i64, ptr %r18, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cmp = icmp slt i64 %r18.v, %r20.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r17, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r17.v = load i64, ptr %r17, align 8
  %jz21 = icmp eq i64 %r17.v, 0
  br i1 %jz21, label %i59, label %i56

i56:                                              ; preds = %i55
  %r13.v22 = load i64, ptr %r13, align 8
  store i64 %r13.v22, ptr %r21, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r21.v = load i64, ptr %r21, align 8
  %head23 = call i64 @rt_head(ptr %0, i64 %r21.v)
  store i64 %head23, ptr %r1, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i58:                                              ; preds = %cont26
  br label %i59

i59:                                              ; preds = %i58, %i55
  store i64 0, ptr %r16, align 8
  br label %i60

i60:                                              ; preds = %i59
  %r13.v27 = load i64, ptr %r13, align 8
  store i64 %r13.v27, ptr %r25, align 8
  br label %i61

i61:                                              ; preds = %i60
  %r25.v = load i64, ptr %r25, align 8
  %head28 = call i64 @rt_head(ptr %0, i64 %r25.v)
  store i64 %head28, ptr %r24, align 8
  %guard29 = call i64 @rt_faulted(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i62:                                              ; preds = %cont31
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %r26, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r24.v = load i64, ptr %r24, align 8
  %r26.v = load i64, ptr %r26, align 8
  %cmp32 = icmp sgt i64 %r24.v, %r26.v
  %cmpw33 = zext i1 %cmp32 to i64
  store i64 %cmpw33, ptr %r23, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r23.v = load i64, ptr %r23, align 8
  %jz34 = icmp eq i64 %r23.v, 0
  br i1 %jz34, label %i68, label %i65

i65:                                              ; preds = %i64
  %r13.v35 = load i64, ptr %r13, align 8
  store i64 %r13.v35, ptr %r27, align 8
  br label %i66

i66:                                              ; preds = %i65
  %r27.v = load i64, ptr %r27, align 8
  %head36 = call i64 @rt_head(ptr %0, i64 %r27.v)
  store i64 %head36, ptr %r4, align 8
  %guard37 = call i64 @rt_faulted(ptr %0)
  %trip38 = icmp ne i64 %guard37, 0
  br i1 %trip38, label %exit, label %cont39

i67:                                              ; preds = %cont39
  br label %i68

i68:                                              ; preds = %i67, %i64
  store i64 0, ptr %r22, align 8
  br label %i69

i69:                                              ; preds = %i68
  store i64 0, ptr %r15, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r6.v40 = load i64, ptr %r6, align 8
  store i64 %r6.v40, ptr %r28, align 8
  br label %i71

i71:                                              ; preds = %i70
  %r28.v = load i64, ptr %r28, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r28.v)
  store i64 %tail, ptr %r6, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i72:                                              ; preds = %cont43
  store i64 0, ptr %r12, align 8
  br label %i73

i73:                                              ; preds = %i72
  %guard44 = call i64 @rt_tick(ptr %0)
  %trip45 = icmp ne i64 %guard44, 0
  br i1 %trip45, label %exit, label %cont46

i74:                                              ; preds = %i48
  store i64 0, ptr %r5, align 8
  br label %i75

i75:                                              ; preds = %i74
  %r4.v47 = load i64, ptr %r4, align 8
  store i64 %r4.v47, ptr %r29, align 8
  br label %i76

i76:                                              ; preds = %i75
  %r1.v48 = load i64, ptr %r1, align 8
  store i64 %r1.v48, ptr %r30, align 8
  br label %i77

i77:                                              ; preds = %i76
  %r29.v = load i64, ptr %r29, align 8
  %r30.v = load i64, ptr %r30, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r29.v, i64 %r30.v)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont49

i78:                                              ; preds = %cont49
  %rr.v51 = load i64, ptr %rr, align 8
  ret i64 %rr.v51

exit:                                             ; preds = %trap, %i73, %i71, %i66, %i61, %i57, %i52, %i50, %i40, %i34, %i33
  ret i64 0

cont:                                             ; preds = %i33
  br label %i34

cont4:                                            ; preds = %i34
  br label %i35

cont8:                                            ; preds = %i40
  %a0.v9 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_skip.0"(ptr %0, i64 %a0.v9, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i41

cont15:                                           ; preds = %i50
  br label %i51

cont19:                                           ; preds = %i52
  br label %i53

cont26:                                           ; preds = %i57
  br label %i58

cont31:                                           ; preds = %i61
  br label %i62

cont39:                                           ; preds = %i66
  br label %i67

cont43:                                           ; preds = %i71
  br label %i72

cont46:                                           ; preds = %i73
  br label %i42

trap:                                             ; preds = %i77
  %trap50 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont49:                                           ; preds = %i77
  store i64 %res, ptr %rr, align 8
  br label %i78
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
  br label %i30

i30:                                              ; preds = %i0
  br label %i79

i79:                                              ; preds = %i30
  store i64 5, ptr %r2, align 8
  br label %i80

i80:                                              ; preds = %i79
  store i64 1, ptr %r4, align 8
  br label %i81

i81:                                              ; preds = %i80
  store i64 0, ptr %r5, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i83:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i84:                                              ; preds = %cont4
  store i64 2, ptr %r8, align 8
  br label %i85

i85:                                              ; preds = %i84
  store i64 4, ptr %r10, align 8
  br label %i86

i86:                                              ; preds = %i85
  store i64 0, ptr %r11, align 8
  br label %i87

i87:                                              ; preds = %i86
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons5, ptr %r9, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i88:                                              ; preds = %cont8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons9, ptr %r7, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i89:                                              ; preds = %cont12
  store i64 9, ptr %r14, align 8
  br label %i90

i90:                                              ; preds = %i89
  store i64 3, ptr %r16, align 8
  br label %i91

i91:                                              ; preds = %i90
  store i64 0, ptr %r17, align 8
  br label %i92

i92:                                              ; preds = %i91
  %r16.v = load i64, ptr %r16, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r16.v, i64 %r17.v)
  store i64 %cons13, ptr %r15, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i93:                                              ; preds = %cont16
  %r14.v = load i64, ptr %r14, align 8
  %r15.v = load i64, ptr %r15, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r15.v)
  store i64 %cons17, ptr %r13, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i94:                                              ; preds = %cont20
  store i64 0, ptr %r18, align 8
  br label %i95

i95:                                              ; preds = %i94
  %r13.v = load i64, ptr %r13, align 8
  %r18.v = load i64, ptr %r18, align 8
  %cons21 = call i64 @rt_cons(ptr %0, i64 %r13.v, i64 %r18.v)
  store i64 %cons21, ptr %r12, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i96:                                              ; preds = %cont24
  %r7.v = load i64, ptr %r7, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons25 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r12.v)
  store i64 %cons25, ptr %r6, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i97:                                              ; preds = %cont28
  %r1.v = load i64, ptr %r1, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons29 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r6.v)
  store i64 %cons29, ptr %r0, align 8
  %guard30 = call i64 @rt_faulted(ptr %0)
  %trip31 = icmp ne i64 %guard30, 0
  br i1 %trip31, label %exit, label %cont32

i98:                                              ; preds = %cont32
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i99

i99:                                              ; preds = %i98
  %guard33 = call i64 @rt_enter(ptr %0)
  %trip34 = icmp ne i64 %guard33, 0
  br i1 %trip34, label %exit, label %cont35

i100:                                             ; preds = %cont35
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i99, %i97, %i96, %i95, %i93, %i92, %i88, %i87, %i83, %i82
  ret i64 0

cont:                                             ; preds = %i82
  br label %i83

cont4:                                            ; preds = %i83
  br label %i84

cont8:                                            ; preds = %i87
  br label %i88

cont12:                                           ; preds = %i88
  br label %i89

cont16:                                           ; preds = %i92
  br label %i93

cont20:                                           ; preds = %i93
  br label %i94

cont24:                                           ; preds = %i95
  br label %i96

cont28:                                           ; preds = %i96
  br label %i97

cont32:                                           ; preds = %i97
  br label %i98

cont35:                                           ; preds = %i99
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @span.8(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i100
}

; Function Attrs: optsize
define private i64 @"$list_skip.0"(ptr %0, i64 %1, i64 %2) #1 {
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
  store i64 %r0.v, ptr %r2, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i5

i5:                                               ; preds = %cont7, %i4
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %r7, align 8
  br label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %r8, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cmp = icmp ugt i64 %r7.v, %r8.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r6, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i16, label %i9

i9:                                               ; preds = %i8
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r10, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r10.v = load i64, ptr %r10, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r10.v)
  store i64 %isempty, ptr %r9, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r9.v = load i64, ptr %r9, align 8
  %jz1 = icmp eq i64 %r9.v, 0
  br i1 %jz1, label %i14, label %i12

i12:                                              ; preds = %i11
  store i64 0, ptr %r5, align 8
  br label %i13

i13:                                              ; preds = %i12
  br label %i15

i14:                                              ; preds = %i11
  store i64 1, ptr %r5, align 8
  br label %i15

i15:                                              ; preds = %i14, %i13
  br label %i17

i16:                                              ; preds = %i8
  store i64 0, ptr %r5, align 8
  br label %i17

i17:                                              ; preds = %i16, %i15
  %r5.v = load i64, ptr %r5, align 8
  %jz2 = icmp eq i64 %r5.v, 0
  br i1 %jz2, label %i27, label %i18

i18:                                              ; preds = %i17
  %r2.v3 = load i64, ptr %r2, align 8
  store i64 %r2.v3, ptr %r13, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r13.v = load i64, ptr %r13, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r13.v)
  store i64 %tail, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i20:                                              ; preds = %cont
  store i64 0, ptr %r12, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r3.v4 = load i64, ptr %r3, align 8
  store i64 %r3.v4, ptr %r15, align 8
  br label %i22

i22:                                              ; preds = %i21
  store i64 1, ptr %r16, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %ssub = call i64 @llvm.usub.sat.i64(i64 %r15.v, i64 %r16.v)
  store i64 %ssub, ptr %r3, align 8
  br label %i24

i24:                                              ; preds = %i23
  store i64 0, ptr %r14, align 8
  br label %i25

i25:                                              ; preds = %i24
  store i64 0, ptr %r11, align 8
  br label %i26

i26:                                              ; preds = %i25
  %guard5 = call i64 @rt_tick(ptr %0)
  %trip6 = icmp ne i64 %guard5, 0
  br i1 %trip6, label %exit, label %cont7

i27:                                              ; preds = %i17
  store i64 0, ptr %r4, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r2.v8 = load i64, ptr %r2, align 8
  store i64 %r2.v8, ptr %rr, align 8
  br label %i29

i29:                                              ; preds = %i28
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i26, %i19
  ret i64 0

cont:                                             ; preds = %i19
  br label %i20

cont7:                                            ; preds = %i26
  br label %i5
}

; Function Attrs: optsize
define private i64 @span.8(ptr %0, i64 %1) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i31

i31:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i33

i33:                                              ; preds = %i32
  %r3.v = load i64, ptr %r3, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r3.v)
  store i64 %head, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i34:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r2.v)
  store i64 %head1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i35:                                              ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r4, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r7, align 8
  br label %i37

i37:                                              ; preds = %i36
  store i64 1, ptr %r8, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %a0, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %a1, align 8
  br label %i40

i40:                                              ; preds = %i39
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i41:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r6, align 8
  br label %i42

i42:                                              ; preds = %cont46, %i41
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r11, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r11.v = load i64, ptr %r11, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r11.v)
  store i64 %isempty, ptr %r10, align 8
  br label %i44

i44:                                              ; preds = %i43
  %r10.v = load i64, ptr %r10, align 8
  %jz = icmp eq i64 %r10.v, 0
  br i1 %jz, label %i47, label %i45

i45:                                              ; preds = %i44
  store i64 0, ptr %r9, align 8
  br label %i46

i46:                                              ; preds = %i45
  br label %i48

i47:                                              ; preds = %i44
  store i64 1, ptr %r9, align 8
  br label %i48

i48:                                              ; preds = %i47, %i46
  %r9.v = load i64, ptr %r9, align 8
  %jz10 = icmp eq i64 %r9.v, 0
  br i1 %jz10, label %i74, label %i49

i49:                                              ; preds = %i48
  %r6.v11 = load i64, ptr %r6, align 8
  store i64 %r6.v11, ptr %r14, align 8
  br label %i50

i50:                                              ; preds = %i49
  %r14.v = load i64, ptr %r14, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r14.v)
  store i64 %head12, ptr %r13, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i51:                                              ; preds = %cont15
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %r19, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r19.v = load i64, ptr %r19, align 8
  %head16 = call i64 @rt_head(ptr %0, i64 %r19.v)
  store i64 %head16, ptr %r18, align 8
  %guard17 = call i64 @rt_faulted(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i53:                                              ; preds = %cont19
  %r1.v20 = load i64, ptr %r1, align 8
  store i64 %r1.v20, ptr %r20, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r18.v = load i64, ptr %r18, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cmp = icmp slt i64 %r18.v, %r20.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r17, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r17.v = load i64, ptr %r17, align 8
  %jz21 = icmp eq i64 %r17.v, 0
  br i1 %jz21, label %i59, label %i56

i56:                                              ; preds = %i55
  %r13.v22 = load i64, ptr %r13, align 8
  store i64 %r13.v22, ptr %r21, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r21.v = load i64, ptr %r21, align 8
  %head23 = call i64 @rt_head(ptr %0, i64 %r21.v)
  store i64 %head23, ptr %r1, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i58:                                              ; preds = %cont26
  br label %i59

i59:                                              ; preds = %i58, %i55
  store i64 0, ptr %r16, align 8
  br label %i60

i60:                                              ; preds = %i59
  %r13.v27 = load i64, ptr %r13, align 8
  store i64 %r13.v27, ptr %r25, align 8
  br label %i61

i61:                                              ; preds = %i60
  %r25.v = load i64, ptr %r25, align 8
  %head28 = call i64 @rt_head(ptr %0, i64 %r25.v)
  store i64 %head28, ptr %r24, align 8
  %guard29 = call i64 @rt_faulted(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i62:                                              ; preds = %cont31
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %r26, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r24.v = load i64, ptr %r24, align 8
  %r26.v = load i64, ptr %r26, align 8
  %cmp32 = icmp sgt i64 %r24.v, %r26.v
  %cmpw33 = zext i1 %cmp32 to i64
  store i64 %cmpw33, ptr %r23, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r23.v = load i64, ptr %r23, align 8
  %jz34 = icmp eq i64 %r23.v, 0
  br i1 %jz34, label %i68, label %i65

i65:                                              ; preds = %i64
  %r13.v35 = load i64, ptr %r13, align 8
  store i64 %r13.v35, ptr %r27, align 8
  br label %i66

i66:                                              ; preds = %i65
  %r27.v = load i64, ptr %r27, align 8
  %head36 = call i64 @rt_head(ptr %0, i64 %r27.v)
  store i64 %head36, ptr %r4, align 8
  %guard37 = call i64 @rt_faulted(ptr %0)
  %trip38 = icmp ne i64 %guard37, 0
  br i1 %trip38, label %exit, label %cont39

i67:                                              ; preds = %cont39
  br label %i68

i68:                                              ; preds = %i67, %i64
  store i64 0, ptr %r22, align 8
  br label %i69

i69:                                              ; preds = %i68
  store i64 0, ptr %r15, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r6.v40 = load i64, ptr %r6, align 8
  store i64 %r6.v40, ptr %r28, align 8
  br label %i71

i71:                                              ; preds = %i70
  %r28.v = load i64, ptr %r28, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r28.v)
  store i64 %tail, ptr %r6, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i72:                                              ; preds = %cont43
  store i64 0, ptr %r12, align 8
  br label %i73

i73:                                              ; preds = %i72
  %guard44 = call i64 @rt_tick(ptr %0)
  %trip45 = icmp ne i64 %guard44, 0
  br i1 %trip45, label %exit, label %cont46

i74:                                              ; preds = %i48
  store i64 0, ptr %r5, align 8
  br label %i75

i75:                                              ; preds = %i74
  %r4.v47 = load i64, ptr %r4, align 8
  store i64 %r4.v47, ptr %r29, align 8
  br label %i76

i76:                                              ; preds = %i75
  %r1.v48 = load i64, ptr %r1, align 8
  store i64 %r1.v48, ptr %r30, align 8
  br label %i77

i77:                                              ; preds = %i76
  %r29.v = load i64, ptr %r29, align 8
  %r30.v = load i64, ptr %r30, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r29.v, i64 %r30.v)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont49

i78:                                              ; preds = %cont49
  %rr.v51 = load i64, ptr %rr, align 8
  ret i64 %rr.v51

exit:                                             ; preds = %trap, %i73, %i71, %i66, %i61, %i57, %i52, %i50, %i40, %i34, %i33
  ret i64 0

cont:                                             ; preds = %i33
  br label %i34

cont4:                                            ; preds = %i34
  br label %i35

cont8:                                            ; preds = %i40
  %a0.v9 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_skip.0"(ptr %0, i64 %a0.v9, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i41

cont15:                                           ; preds = %i50
  br label %i51

cont19:                                           ; preds = %i52
  br label %i53

cont26:                                           ; preds = %i57
  br label %i58

cont31:                                           ; preds = %i61
  br label %i62

cont39:                                           ; preds = %i66
  br label %i67

cont43:                                           ; preds = %i71
  br label %i72

cont46:                                           ; preds = %i73
  br label %i42

trap:                                             ; preds = %i77
  %trap50 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont49:                                           ; preds = %i77
  store i64 %res, ptr %rr, align 8
  br label %i78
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
  br label %i30

i30:                                              ; preds = %i0
  br label %i79

i79:                                              ; preds = %i30
  store i64 5, ptr %r2, align 8
  br label %i80

i80:                                              ; preds = %i79
  store i64 1, ptr %r4, align 8
  br label %i81

i81:                                              ; preds = %i80
  store i64 0, ptr %r5, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i83:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i84:                                              ; preds = %cont4
  store i64 2, ptr %r8, align 8
  br label %i85

i85:                                              ; preds = %i84
  store i64 4, ptr %r10, align 8
  br label %i86

i86:                                              ; preds = %i85
  store i64 0, ptr %r11, align 8
  br label %i87

i87:                                              ; preds = %i86
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons5, ptr %r9, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i88:                                              ; preds = %cont8
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons9, ptr %r7, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i89:                                              ; preds = %cont12
  store i64 9, ptr %r14, align 8
  br label %i90

i90:                                              ; preds = %i89
  store i64 3, ptr %r16, align 8
  br label %i91

i91:                                              ; preds = %i90
  store i64 0, ptr %r17, align 8
  br label %i92

i92:                                              ; preds = %i91
  %r16.v = load i64, ptr %r16, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons13 = call i64 @rt_cons(ptr %0, i64 %r16.v, i64 %r17.v)
  store i64 %cons13, ptr %r15, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i93:                                              ; preds = %cont16
  %r14.v = load i64, ptr %r14, align 8
  %r15.v = load i64, ptr %r15, align 8
  %cons17 = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r15.v)
  store i64 %cons17, ptr %r13, align 8
  %guard18 = call i64 @rt_faulted(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i94:                                              ; preds = %cont20
  store i64 0, ptr %r18, align 8
  br label %i95

i95:                                              ; preds = %i94
  %r13.v = load i64, ptr %r13, align 8
  %r18.v = load i64, ptr %r18, align 8
  %cons21 = call i64 @rt_cons(ptr %0, i64 %r13.v, i64 %r18.v)
  store i64 %cons21, ptr %r12, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i96:                                              ; preds = %cont24
  %r7.v = load i64, ptr %r7, align 8
  %r12.v = load i64, ptr %r12, align 8
  %cons25 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r12.v)
  store i64 %cons25, ptr %r6, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i97:                                              ; preds = %cont28
  %r1.v = load i64, ptr %r1, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons29 = call i64 @rt_cons(ptr %0, i64 %r1.v, i64 %r6.v)
  store i64 %cons29, ptr %r0, align 8
  %guard30 = call i64 @rt_faulted(ptr %0)
  %trip31 = icmp ne i64 %guard30, 0
  br i1 %trip31, label %exit, label %cont32

i98:                                              ; preds = %cont32
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %a0, align 8
  br label %i99

i99:                                              ; preds = %i98
  %guard33 = call i64 @rt_enter(ptr %0)
  %trip34 = icmp ne i64 %guard33, 0
  br i1 %trip34, label %exit, label %cont35

i100:                                             ; preds = %cont35
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i99, %i97, %i96, %i95, %i93, %i92, %i88, %i87, %i83, %i82
  ret i64 0

cont:                                             ; preds = %i82
  br label %i83

cont4:                                            ; preds = %i83
  br label %i84

cont8:                                            ; preds = %i87
  br label %i88

cont12:                                           ; preds = %i88
  br label %i89

cont16:                                           ; preds = %i92
  br label %i93

cont20:                                           ; preds = %i93
  br label %i94

cont24:                                           ; preds = %i95
  br label %i96

cont28:                                           ; preds = %i96
  br label %i97

cont32:                                           ; preds = %i97
  br label %i98

cont35:                                           ; preds = %i99
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @span.8(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i100
}

; Function Attrs: minsize optsize
define private i64 @"$list_skip.0"(ptr %0, i64 %1, i64 %2) #1 {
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
  store i64 %r0.v, ptr %r2, align 8
  br label %i4

i4:                                               ; preds = %i3
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r3, align 8
  br label %i5

i5:                                               ; preds = %cont7, %i4
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %r7, align 8
  br label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %r8, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r7.v = load i64, ptr %r7, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cmp = icmp ugt i64 %r7.v, %r8.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r6, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i16, label %i9

i9:                                               ; preds = %i8
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r10, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r10.v = load i64, ptr %r10, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r10.v)
  store i64 %isempty, ptr %r9, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r9.v = load i64, ptr %r9, align 8
  %jz1 = icmp eq i64 %r9.v, 0
  br i1 %jz1, label %i14, label %i12

i12:                                              ; preds = %i11
  store i64 0, ptr %r5, align 8
  br label %i13

i13:                                              ; preds = %i12
  br label %i15

i14:                                              ; preds = %i11
  store i64 1, ptr %r5, align 8
  br label %i15

i15:                                              ; preds = %i14, %i13
  br label %i17

i16:                                              ; preds = %i8
  store i64 0, ptr %r5, align 8
  br label %i17

i17:                                              ; preds = %i16, %i15
  %r5.v = load i64, ptr %r5, align 8
  %jz2 = icmp eq i64 %r5.v, 0
  br i1 %jz2, label %i27, label %i18

i18:                                              ; preds = %i17
  %r2.v3 = load i64, ptr %r2, align 8
  store i64 %r2.v3, ptr %r13, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r13.v = load i64, ptr %r13, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r13.v)
  store i64 %tail, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i20:                                              ; preds = %cont
  store i64 0, ptr %r12, align 8
  br label %i21

i21:                                              ; preds = %i20
  %r3.v4 = load i64, ptr %r3, align 8
  store i64 %r3.v4, ptr %r15, align 8
  br label %i22

i22:                                              ; preds = %i21
  store i64 1, ptr %r16, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %ssub = call i64 @llvm.usub.sat.i64(i64 %r15.v, i64 %r16.v)
  store i64 %ssub, ptr %r3, align 8
  br label %i24

i24:                                              ; preds = %i23
  store i64 0, ptr %r14, align 8
  br label %i25

i25:                                              ; preds = %i24
  store i64 0, ptr %r11, align 8
  br label %i26

i26:                                              ; preds = %i25
  %guard5 = call i64 @rt_tick(ptr %0)
  %trip6 = icmp ne i64 %guard5, 0
  br i1 %trip6, label %exit, label %cont7

i27:                                              ; preds = %i17
  store i64 0, ptr %r4, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r2.v8 = load i64, ptr %r2, align 8
  store i64 %r2.v8, ptr %rr, align 8
  br label %i29

i29:                                              ; preds = %i28
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i26, %i19
  ret i64 0

cont:                                             ; preds = %i19
  br label %i20

cont7:                                            ; preds = %i26
  br label %i5
}

; Function Attrs: minsize optsize
define private i64 @span.8(ptr %0, i64 %1) #1 {
prologue:
  %a0 = alloca i64, align 8
  store i64 %1, ptr %a0, align 8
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i31

i31:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i33

i33:                                              ; preds = %i32
  %r3.v = load i64, ptr %r3, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r3.v)
  store i64 %head, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i34:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r2.v)
  store i64 %head1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i35:                                              ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r4, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r7, align 8
  br label %i37

i37:                                              ; preds = %i36
  store i64 1, ptr %r8, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %a0, align 8
  br label %i39

i39:                                              ; preds = %i38
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %a1, align 8
  br label %i40

i40:                                              ; preds = %i39
  %guard6 = call i64 @rt_enter(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i41:                                              ; preds = %cont8
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r6, align 8
  br label %i42

i42:                                              ; preds = %cont46, %i41
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r11, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r11.v = load i64, ptr %r11, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r11.v)
  store i64 %isempty, ptr %r10, align 8
  br label %i44

i44:                                              ; preds = %i43
  %r10.v = load i64, ptr %r10, align 8
  %jz = icmp eq i64 %r10.v, 0
  br i1 %jz, label %i47, label %i45

i45:                                              ; preds = %i44
  store i64 0, ptr %r9, align 8
  br label %i46

i46:                                              ; preds = %i45
  br label %i48

i47:                                              ; preds = %i44
  store i64 1, ptr %r9, align 8
  br label %i48

i48:                                              ; preds = %i47, %i46
  %r9.v = load i64, ptr %r9, align 8
  %jz10 = icmp eq i64 %r9.v, 0
  br i1 %jz10, label %i74, label %i49

i49:                                              ; preds = %i48
  %r6.v11 = load i64, ptr %r6, align 8
  store i64 %r6.v11, ptr %r14, align 8
  br label %i50

i50:                                              ; preds = %i49
  %r14.v = load i64, ptr %r14, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r14.v)
  store i64 %head12, ptr %r13, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i51:                                              ; preds = %cont15
  %r13.v = load i64, ptr %r13, align 8
  store i64 %r13.v, ptr %r19, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r19.v = load i64, ptr %r19, align 8
  %head16 = call i64 @rt_head(ptr %0, i64 %r19.v)
  store i64 %head16, ptr %r18, align 8
  %guard17 = call i64 @rt_faulted(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i53:                                              ; preds = %cont19
  %r1.v20 = load i64, ptr %r1, align 8
  store i64 %r1.v20, ptr %r20, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r18.v = load i64, ptr %r18, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cmp = icmp slt i64 %r18.v, %r20.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r17, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r17.v = load i64, ptr %r17, align 8
  %jz21 = icmp eq i64 %r17.v, 0
  br i1 %jz21, label %i59, label %i56

i56:                                              ; preds = %i55
  %r13.v22 = load i64, ptr %r13, align 8
  store i64 %r13.v22, ptr %r21, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r21.v = load i64, ptr %r21, align 8
  %head23 = call i64 @rt_head(ptr %0, i64 %r21.v)
  store i64 %head23, ptr %r1, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i58:                                              ; preds = %cont26
  br label %i59

i59:                                              ; preds = %i58, %i55
  store i64 0, ptr %r16, align 8
  br label %i60

i60:                                              ; preds = %i59
  %r13.v27 = load i64, ptr %r13, align 8
  store i64 %r13.v27, ptr %r25, align 8
  br label %i61

i61:                                              ; preds = %i60
  %r25.v = load i64, ptr %r25, align 8
  %head28 = call i64 @rt_head(ptr %0, i64 %r25.v)
  store i64 %head28, ptr %r24, align 8
  %guard29 = call i64 @rt_faulted(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i62:                                              ; preds = %cont31
  %r4.v = load i64, ptr %r4, align 8
  store i64 %r4.v, ptr %r26, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r24.v = load i64, ptr %r24, align 8
  %r26.v = load i64, ptr %r26, align 8
  %cmp32 = icmp sgt i64 %r24.v, %r26.v
  %cmpw33 = zext i1 %cmp32 to i64
  store i64 %cmpw33, ptr %r23, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r23.v = load i64, ptr %r23, align 8
  %jz34 = icmp eq i64 %r23.v, 0
  br i1 %jz34, label %i68, label %i65

i65:                                              ; preds = %i64
  %r13.v35 = load i64, ptr %r13, align 8
  store i64 %r13.v35, ptr %r27, align 8
  br label %i66

i66:                                              ; preds = %i65
  %r27.v = load i64, ptr %r27, align 8
  %head36 = call i64 @rt_head(ptr %0, i64 %r27.v)
  store i64 %head36, ptr %r4, align 8
  %guard37 = call i64 @rt_faulted(ptr %0)
  %trip38 = icmp ne i64 %guard37, 0
  br i1 %trip38, label %exit, label %cont39

i67:                                              ; preds = %cont39
  br label %i68

i68:                                              ; preds = %i67, %i64
  store i64 0, ptr %r22, align 8
  br label %i69

i69:                                              ; preds = %i68
  store i64 0, ptr %r15, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r6.v40 = load i64, ptr %r6, align 8
  store i64 %r6.v40, ptr %r28, align 8
  br label %i71

i71:                                              ; preds = %i70
  %r28.v = load i64, ptr %r28, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r28.v)
  store i64 %tail, ptr %r6, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i72:                                              ; preds = %cont43
  store i64 0, ptr %r12, align 8
  br label %i73

i73:                                              ; preds = %i72
  %guard44 = call i64 @rt_tick(ptr %0)
  %trip45 = icmp ne i64 %guard44, 0
  br i1 %trip45, label %exit, label %cont46

i74:                                              ; preds = %i48
  store i64 0, ptr %r5, align 8
  br label %i75

i75:                                              ; preds = %i74
  %r4.v47 = load i64, ptr %r4, align 8
  store i64 %r4.v47, ptr %r29, align 8
  br label %i76

i76:                                              ; preds = %i75
  %r1.v48 = load i64, ptr %r1, align 8
  store i64 %r1.v48, ptr %r30, align 8
  br label %i77

i77:                                              ; preds = %i76
  %r29.v = load i64, ptr %r29, align 8
  %r30.v = load i64, ptr %r30, align 8
  %subo = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %r29.v, i64 %r30.v)
  %res = extractvalue { i64, i1 } %subo, 0
  %ovf = extractvalue { i64, i1 } %subo, 1
  br i1 %ovf, label %trap, label %cont49

i78:                                              ; preds = %cont49
  %rr.v51 = load i64, ptr %rr, align 8
  ret i64 %rr.v51

exit:                                             ; preds = %trap, %i73, %i71, %i66, %i61, %i57, %i52, %i50, %i40, %i34, %i33
  ret i64 0

cont:                                             ; preds = %i33
  br label %i34

cont4:                                            ; preds = %i34
  br label %i35

cont8:                                            ; preds = %i40
  %a0.v9 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call = call i64 @"$list_skip.0"(ptr %0, i64 %a0.v9, i64 %a1.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i41

cont15:                                           ; preds = %i50
  br label %i51

cont19:                                           ; preds = %i52
  br label %i53

cont26:                                           ; preds = %i57
  br label %i58

cont31:                                           ; preds = %i61
  br label %i62

cont39:                                           ; preds = %i66
  br label %i67

cont43:                                           ; preds = %i71
  br label %i72

cont46:                                           ; preds = %i73
  br label %i42

trap:                                             ; preds = %i77
  %trap50 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont49:                                           ; preds = %i77
  store i64 %res, ptr %rr, align 8
  br label %i78
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
