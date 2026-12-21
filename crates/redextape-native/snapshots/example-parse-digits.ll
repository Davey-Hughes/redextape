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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i29

i29:                                              ; preds = %i0
  store i64 52, ptr %r2, align 8
  br label %i30

i30:                                              ; preds = %i29
  store i64 50, ptr %r4, align 8
  br label %i31

i31:                                              ; preds = %i30
  store i64 0, ptr %r5, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i33:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i34:                                              ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i35

i35:                                              ; preds = %i34
  %guard5 = call i64 @rt_enter(ptr %0)
  %trip6 = icmp ne i64 %guard5, 0
  br i1 %trip6, label %exit, label %cont7

i36:                                              ; preds = %cont7
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i37

i37:                                              ; preds = %i36
  store i64 42, ptr %r6, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r0.v = load i64, ptr %r0, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r0.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %rr, align 8
  br label %i39

i39:                                              ; preds = %i38
  %rr.v8 = load i64, ptr %rr, align 8
  ret i64 %rr.v8

exit:                                             ; preds = %i35, %i33, %i32
  ret i64 0

cont:                                             ; preds = %i32
  br label %i33

cont4:                                            ; preds = %i33
  br label %i34

cont7:                                            ; preds = %i35
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @parse.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i36
}

define private i64 @parse.0(ptr %0, i64 %1) {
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

i3:                                               ; preds = %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i4

i4:                                               ; preds = %cont9, %i3
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %r6, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r6.v = load i64, ptr %r6, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r6.v)
  store i64 %isempty, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r5.v = load i64, ptr %r5, align 8
  %jz = icmp eq i64 %r5.v, 0
  br i1 %jz, label %i9, label %i7

i7:                                               ; preds = %i6
  store i64 0, ptr %r4, align 8
  br label %i8

i8:                                               ; preds = %i7
  br label %i10

i9:                                               ; preds = %i6
  store i64 1, ptr %r4, align 8
  br label %i10

i10:                                              ; preds = %i9, %i8
  %r4.v = load i64, ptr %r4, align 8
  %jz1 = icmp eq i64 %r4.v, 0
  br i1 %jz1, label %i26, label %i11

i11:                                              ; preds = %i10
  %r3.v2 = load i64, ptr %r3, align 8
  store i64 %r3.v2, ptr %r9, align 8
  br label %i12

i12:                                              ; preds = %i11
  %r9.v = load i64, ptr %r9, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head, ptr %r8, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i13:                                              ; preds = %cont
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r13, align 8
  br label %i14

i14:                                              ; preds = %i13
  store i64 10, ptr %r14, align 8
  br label %i15

i15:                                              ; preds = %i14
  %r13.v = load i64, ptr %r13, align 8
  %r14.v = load i64, ptr %r14, align 8
  %mulo = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r13.v, i64 %r14.v)
  %prod = extractvalue { i64, i1 } %mulo, 0
  %ovf = extractvalue { i64, i1 } %mulo, 1
  %smul = select i1 %ovf, i64 -1, i64 %prod
  store i64 %smul, ptr %r12, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r16, align 8
  br label %i17

i17:                                              ; preds = %i16
  store i64 48, ptr %r17, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r16.v = load i64, ptr %r16, align 8
  %r17.v = load i64, ptr %r17, align 8
  %ssub = call i64 @llvm.usub.sat.i64(i64 %r16.v, i64 %r17.v)
  store i64 %ssub, ptr %r15, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r12.v = load i64, ptr %r12, align 8
  %r15.v = load i64, ptr %r15, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r12.v, i64 %r15.v)
  store i64 %sadd, ptr %r1, align 8
  br label %i20

i20:                                              ; preds = %i19
  store i64 0, ptr %r11, align 8
  br label %i21

i21:                                              ; preds = %i20
  store i64 0, ptr %r10, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r3.v3 = load i64, ptr %r3, align 8
  store i64 %r3.v3, ptr %r18, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r18.v = load i64, ptr %r18, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r18.v)
  store i64 %tail, ptr %r3, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i24:                                              ; preds = %cont6
  store i64 0, ptr %r7, align 8
  br label %i25

i25:                                              ; preds = %i24
  %guard7 = call i64 @rt_tick(ptr %0)
  %trip8 = icmp ne i64 %guard7, 0
  br i1 %trip8, label %exit, label %cont9

i26:                                              ; preds = %i10
  store i64 0, ptr %r2, align 8
  br label %i27

i27:                                              ; preds = %i26
  %r1.v10 = load i64, ptr %r1, align 8
  store i64 %r1.v10, ptr %rr, align 8
  br label %i28

i28:                                              ; preds = %i27
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i25, %i23, %i12
  ret i64 0

cont:                                             ; preds = %i12
  br label %i13

cont6:                                            ; preds = %i23
  br label %i24

cont9:                                            ; preds = %i25
  br label %i4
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i29

i29:                                              ; preds = %i0
  store i64 52, ptr %r2, align 8
  br label %i30

i30:                                              ; preds = %i29
  store i64 50, ptr %r4, align 8
  br label %i31

i31:                                              ; preds = %i30
  store i64 0, ptr %r5, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i33:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i34:                                              ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i35

i35:                                              ; preds = %i34
  %guard5 = call i64 @rt_enter(ptr %0)
  %trip6 = icmp ne i64 %guard5, 0
  br i1 %trip6, label %exit, label %cont7

i36:                                              ; preds = %cont7
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i37

i37:                                              ; preds = %i36
  store i64 42, ptr %r6, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r0.v = load i64, ptr %r0, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r0.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %rr, align 8
  br label %i39

i39:                                              ; preds = %i38
  %rr.v8 = load i64, ptr %rr, align 8
  ret i64 %rr.v8

exit:                                             ; preds = %i35, %i33, %i32
  ret i64 0

cont:                                             ; preds = %i32
  br label %i33

cont4:                                            ; preds = %i33
  br label %i34

cont7:                                            ; preds = %i35
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @parse.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i36
}

; Function Attrs: optsize
define private i64 @parse.0(ptr %0, i64 %1) #1 {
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

i3:                                               ; preds = %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i4

i4:                                               ; preds = %cont9, %i3
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %r6, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r6.v = load i64, ptr %r6, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r6.v)
  store i64 %isempty, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r5.v = load i64, ptr %r5, align 8
  %jz = icmp eq i64 %r5.v, 0
  br i1 %jz, label %i9, label %i7

i7:                                               ; preds = %i6
  store i64 0, ptr %r4, align 8
  br label %i8

i8:                                               ; preds = %i7
  br label %i10

i9:                                               ; preds = %i6
  store i64 1, ptr %r4, align 8
  br label %i10

i10:                                              ; preds = %i9, %i8
  %r4.v = load i64, ptr %r4, align 8
  %jz1 = icmp eq i64 %r4.v, 0
  br i1 %jz1, label %i26, label %i11

i11:                                              ; preds = %i10
  %r3.v2 = load i64, ptr %r3, align 8
  store i64 %r3.v2, ptr %r9, align 8
  br label %i12

i12:                                              ; preds = %i11
  %r9.v = load i64, ptr %r9, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head, ptr %r8, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i13:                                              ; preds = %cont
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r13, align 8
  br label %i14

i14:                                              ; preds = %i13
  store i64 10, ptr %r14, align 8
  br label %i15

i15:                                              ; preds = %i14
  %r13.v = load i64, ptr %r13, align 8
  %r14.v = load i64, ptr %r14, align 8
  %mulo = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r13.v, i64 %r14.v)
  %prod = extractvalue { i64, i1 } %mulo, 0
  %ovf = extractvalue { i64, i1 } %mulo, 1
  %smul = select i1 %ovf, i64 -1, i64 %prod
  store i64 %smul, ptr %r12, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r16, align 8
  br label %i17

i17:                                              ; preds = %i16
  store i64 48, ptr %r17, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r16.v = load i64, ptr %r16, align 8
  %r17.v = load i64, ptr %r17, align 8
  %ssub = call i64 @llvm.usub.sat.i64(i64 %r16.v, i64 %r17.v)
  store i64 %ssub, ptr %r15, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r12.v = load i64, ptr %r12, align 8
  %r15.v = load i64, ptr %r15, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r12.v, i64 %r15.v)
  store i64 %sadd, ptr %r1, align 8
  br label %i20

i20:                                              ; preds = %i19
  store i64 0, ptr %r11, align 8
  br label %i21

i21:                                              ; preds = %i20
  store i64 0, ptr %r10, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r3.v3 = load i64, ptr %r3, align 8
  store i64 %r3.v3, ptr %r18, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r18.v = load i64, ptr %r18, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r18.v)
  store i64 %tail, ptr %r3, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i24:                                              ; preds = %cont6
  store i64 0, ptr %r7, align 8
  br label %i25

i25:                                              ; preds = %i24
  %guard7 = call i64 @rt_tick(ptr %0)
  %trip8 = icmp ne i64 %guard7, 0
  br i1 %trip8, label %exit, label %cont9

i26:                                              ; preds = %i10
  store i64 0, ptr %r2, align 8
  br label %i27

i27:                                              ; preds = %i26
  %r1.v10 = load i64, ptr %r1, align 8
  store i64 %r1.v10, ptr %rr, align 8
  br label %i28

i28:                                              ; preds = %i27
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i25, %i23, %i12
  ret i64 0

cont:                                             ; preds = %i12
  br label %i13

cont6:                                            ; preds = %i23
  br label %i24

cont9:                                            ; preds = %i25
  br label %i4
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i29

i29:                                              ; preds = %i0
  store i64 52, ptr %r2, align 8
  br label %i30

i30:                                              ; preds = %i29
  store i64 50, ptr %r4, align 8
  br label %i31

i31:                                              ; preds = %i30
  store i64 0, ptr %r5, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i33:                                              ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i34:                                              ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i35

i35:                                              ; preds = %i34
  %guard5 = call i64 @rt_enter(ptr %0)
  %trip6 = icmp ne i64 %guard5, 0
  br i1 %trip6, label %exit, label %cont7

i36:                                              ; preds = %cont7
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i37

i37:                                              ; preds = %i36
  store i64 42, ptr %r6, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r0.v = load i64, ptr %r0, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r0.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %rr, align 8
  br label %i39

i39:                                              ; preds = %i38
  %rr.v8 = load i64, ptr %rr, align 8
  ret i64 %rr.v8

exit:                                             ; preds = %i35, %i33, %i32
  ret i64 0

cont:                                             ; preds = %i32
  br label %i33

cont4:                                            ; preds = %i33
  br label %i34

cont7:                                            ; preds = %i35
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @parse.0(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i36
}

; Function Attrs: minsize optsize
define private i64 @parse.0(ptr %0, i64 %1) #1 {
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

i3:                                               ; preds = %i2
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i4

i4:                                               ; preds = %cont9, %i3
  %r3.v = load i64, ptr %r3, align 8
  store i64 %r3.v, ptr %r6, align 8
  br label %i5

i5:                                               ; preds = %i4
  %r6.v = load i64, ptr %r6, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r6.v)
  store i64 %isempty, ptr %r5, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r5.v = load i64, ptr %r5, align 8
  %jz = icmp eq i64 %r5.v, 0
  br i1 %jz, label %i9, label %i7

i7:                                               ; preds = %i6
  store i64 0, ptr %r4, align 8
  br label %i8

i8:                                               ; preds = %i7
  br label %i10

i9:                                               ; preds = %i6
  store i64 1, ptr %r4, align 8
  br label %i10

i10:                                              ; preds = %i9, %i8
  %r4.v = load i64, ptr %r4, align 8
  %jz1 = icmp eq i64 %r4.v, 0
  br i1 %jz1, label %i26, label %i11

i11:                                              ; preds = %i10
  %r3.v2 = load i64, ptr %r3, align 8
  store i64 %r3.v2, ptr %r9, align 8
  br label %i12

i12:                                              ; preds = %i11
  %r9.v = load i64, ptr %r9, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head, ptr %r8, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i13:                                              ; preds = %cont
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r13, align 8
  br label %i14

i14:                                              ; preds = %i13
  store i64 10, ptr %r14, align 8
  br label %i15

i15:                                              ; preds = %i14
  %r13.v = load i64, ptr %r13, align 8
  %r14.v = load i64, ptr %r14, align 8
  %mulo = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r13.v, i64 %r14.v)
  %prod = extractvalue { i64, i1 } %mulo, 0
  %ovf = extractvalue { i64, i1 } %mulo, 1
  %smul = select i1 %ovf, i64 -1, i64 %prod
  store i64 %smul, ptr %r12, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r16, align 8
  br label %i17

i17:                                              ; preds = %i16
  store i64 48, ptr %r17, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r16.v = load i64, ptr %r16, align 8
  %r17.v = load i64, ptr %r17, align 8
  %ssub = call i64 @llvm.usub.sat.i64(i64 %r16.v, i64 %r17.v)
  store i64 %ssub, ptr %r15, align 8
  br label %i19

i19:                                              ; preds = %i18
  %r12.v = load i64, ptr %r12, align 8
  %r15.v = load i64, ptr %r15, align 8
  %sadd = call i64 @llvm.uadd.sat.i64(i64 %r12.v, i64 %r15.v)
  store i64 %sadd, ptr %r1, align 8
  br label %i20

i20:                                              ; preds = %i19
  store i64 0, ptr %r11, align 8
  br label %i21

i21:                                              ; preds = %i20
  store i64 0, ptr %r10, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r3.v3 = load i64, ptr %r3, align 8
  store i64 %r3.v3, ptr %r18, align 8
  br label %i23

i23:                                              ; preds = %i22
  %r18.v = load i64, ptr %r18, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r18.v)
  store i64 %tail, ptr %r3, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i24:                                              ; preds = %cont6
  store i64 0, ptr %r7, align 8
  br label %i25

i25:                                              ; preds = %i24
  %guard7 = call i64 @rt_tick(ptr %0)
  %trip8 = icmp ne i64 %guard7, 0
  br i1 %trip8, label %exit, label %cont9

i26:                                              ; preds = %i10
  store i64 0, ptr %r2, align 8
  br label %i27

i27:                                              ; preds = %i26
  %r1.v10 = load i64, ptr %r1, align 8
  store i64 %r1.v10, ptr %rr, align 8
  br label %i28

i28:                                              ; preds = %i27
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i25, %i23, %i12
  ret i64 0

cont:                                             ; preds = %i12
  br label %i13

cont6:                                            ; preds = %i23
  br label %i24

cont9:                                            ; preds = %i25
  br label %i4
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
