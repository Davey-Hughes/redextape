;; example-rect-move
;; source:
;;   struct Rect {
;;       x: Int,
;;       y: Int,
;;       w: Int,
;;       h: Int,
;;   }
;;
;;   fn move_right(r: Rect) -> Rect {
;;       Rect { x: r.x + 2, ..r }
;;   }
;;
;;   let a = move_right(Rect { x: 0, y: 0, w: 2, h: 3 });
;;   ([a, move_right(a)].map(|r| r.x), a == Rect { w: 2, h: 3, x: 2, y: 0 })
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i45

i45:                                              ; preds = %i0
  br label %i60

i60:                                              ; preds = %i45
  br label %i84

i84:                                              ; preds = %i60
  br label %i109

i109:                                             ; preds = %i84
  store i64 0, ptr %r2, align 8
  br label %i110

i110:                                             ; preds = %i109
  store i64 0, ptr %r4, align 8
  br label %i111

i111:                                             ; preds = %i110
  store i64 2, ptr %r6, align 8
  br label %i112

i112:                                             ; preds = %i111
  store i64 3, ptr %r8, align 8
  br label %i113

i113:                                             ; preds = %i112
  store i64 0, ptr %r9, align 8
  br label %i114

i114:                                             ; preds = %i113
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons, ptr %r7, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i115:                                             ; preds = %cont
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons1, ptr %r5, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i116:                                             ; preds = %cont4
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons5, ptr %r3, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i117:                                             ; preds = %cont8
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons9, ptr %r1, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i118:                                             ; preds = %cont12
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i119

i119:                                             ; preds = %i118
  %guard13 = call i64 @rt_enter(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i120:                                             ; preds = %cont15
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i121

i121:                                             ; preds = %i120
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r13, align 8
  br label %i122

i122:                                             ; preds = %i121
  %r0.v16 = load i64, ptr %r0, align 8
  store i64 %r0.v16, ptr %r16, align 8
  br label %i123

i123:                                             ; preds = %i122
  %r16.v = load i64, ptr %r16, align 8
  store i64 %r16.v, ptr %a0, align 8
  br label %i124

i124:                                             ; preds = %i123
  %guard17 = call i64 @rt_enter(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i125:                                             ; preds = %cont19
  %rr.v22 = load i64, ptr %rr, align 8
  store i64 %rr.v22, ptr %r15, align 8
  br label %i126

i126:                                             ; preds = %i125
  store i64 0, ptr %r17, align 8
  br label %i127

i127:                                             ; preds = %i126
  %r15.v = load i64, ptr %r15, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons23 = call i64 @rt_cons(ptr %0, i64 %r15.v, i64 %r17.v)
  store i64 %cons23, ptr %r14, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i128:                                             ; preds = %cont26
  %r13.v = load i64, ptr %r13, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cons27 = call i64 @rt_cons(ptr %0, i64 %r13.v, i64 %r14.v)
  store i64 %cons27, ptr %r11, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i129:                                             ; preds = %cont30
  store i64 0, ptr %r18, align 8
  br label %i130

i130:                                             ; preds = %i129
  store i64 0, ptr %r19, align 8
  br label %i131

i131:                                             ; preds = %i130
  %r18.v = load i64, ptr %r18, align 8
  %r19.v = load i64, ptr %r19, align 8
  %cons31 = call i64 @rt_cons(ptr %0, i64 %r18.v, i64 %r19.v)
  store i64 %cons31, ptr %r12, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i132:                                             ; preds = %cont34
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a0, align 8
  br label %i133

i133:                                             ; preds = %i132
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %a1, align 8
  br label %i134

i134:                                             ; preds = %i133
  %guard35 = call i64 @rt_enter(ptr %0)
  %trip36 = icmp ne i64 %guard35, 0
  br i1 %trip36, label %exit, label %cont37

i135:                                             ; preds = %cont37
  %rr.v40 = load i64, ptr %rr, align 8
  store i64 %rr.v40, ptr %r10, align 8
  br label %i136

i136:                                             ; preds = %i135
  %r0.v41 = load i64, ptr %r0, align 8
  store i64 %r0.v41, ptr %r22, align 8
  br label %i137

i137:                                             ; preds = %i136
  store i64 2, ptr %r24, align 8
  br label %i138

i138:                                             ; preds = %i137
  store i64 3, ptr %r25, align 8
  br label %i139

i139:                                             ; preds = %i138
  store i64 2, ptr %r26, align 8
  br label %i140

i140:                                             ; preds = %i139
  store i64 0, ptr %r27, align 8
  br label %i141

i141:                                             ; preds = %i140
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %r28, align 8
  br label %i142

i142:                                             ; preds = %i141
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %r30, align 8
  br label %i143

i143:                                             ; preds = %i142
  %r24.v = load i64, ptr %r24, align 8
  store i64 %r24.v, ptr %r32, align 8
  br label %i144

i144:                                             ; preds = %i143
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r34, align 8
  br label %i145

i145:                                             ; preds = %i144
  store i64 0, ptr %r35, align 8
  br label %i146

i146:                                             ; preds = %i145
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons42 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons42, ptr %r33, align 8
  %guard43 = call i64 @rt_faulted(ptr %0)
  %trip44 = icmp ne i64 %guard43, 0
  br i1 %trip44, label %exit, label %cont45

i147:                                             ; preds = %cont45
  %r32.v = load i64, ptr %r32, align 8
  %r33.v = load i64, ptr %r33, align 8
  %cons46 = call i64 @rt_cons(ptr %0, i64 %r32.v, i64 %r33.v)
  store i64 %cons46, ptr %r31, align 8
  %guard47 = call i64 @rt_faulted(ptr %0)
  %trip48 = icmp ne i64 %guard47, 0
  br i1 %trip48, label %exit, label %cont49

i148:                                             ; preds = %cont49
  %r30.v = load i64, ptr %r30, align 8
  %r31.v = load i64, ptr %r31, align 8
  %cons50 = call i64 @rt_cons(ptr %0, i64 %r30.v, i64 %r31.v)
  store i64 %cons50, ptr %r29, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i149:                                             ; preds = %cont53
  %r28.v = load i64, ptr %r28, align 8
  %r29.v = load i64, ptr %r29, align 8
  %cons54 = call i64 @rt_cons(ptr %0, i64 %r28.v, i64 %r29.v)
  store i64 %cons54, ptr %r23, align 8
  %guard55 = call i64 @rt_faulted(ptr %0)
  %trip56 = icmp ne i64 %guard55, 0
  br i1 %trip56, label %exit, label %cont57

i150:                                             ; preds = %cont57
  %r22.v = load i64, ptr %r22, align 8
  store i64 %r22.v, ptr %a0, align 8
  br label %i151

i151:                                             ; preds = %i150
  %r23.v = load i64, ptr %r23, align 8
  store i64 %r23.v, ptr %a1, align 8
  br label %i152

i152:                                             ; preds = %i151
  %guard58 = call i64 @rt_enter(ptr %0)
  %trip59 = icmp ne i64 %guard58, 0
  br i1 %trip59, label %exit, label %cont60

i153:                                             ; preds = %cont60
  %rr.v64 = load i64, ptr %rr, align 8
  store i64 %rr.v64, ptr %r21, align 8
  br label %i154

i154:                                             ; preds = %i153
  store i64 0, ptr %r36, align 8
  br label %i155

i155:                                             ; preds = %i154
  %r21.v = load i64, ptr %r21, align 8
  %r36.v = load i64, ptr %r36, align 8
  %cons65 = call i64 @rt_cons(ptr %0, i64 %r21.v, i64 %r36.v)
  store i64 %cons65, ptr %r20, align 8
  %guard66 = call i64 @rt_faulted(ptr %0)
  %trip67 = icmp ne i64 %guard66, 0
  br i1 %trip67, label %exit, label %cont68

i156:                                             ; preds = %cont68
  %r10.v = load i64, ptr %r10, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cons69 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r20.v)
  store i64 %cons69, ptr %rr, align 8
  %guard70 = call i64 @rt_faulted(ptr %0)
  %trip71 = icmp ne i64 %guard70, 0
  br i1 %trip71, label %exit, label %cont72

i157:                                             ; preds = %cont72
  %rr.v73 = load i64, ptr %rr, align 8
  ret i64 %rr.v73

exit:                                             ; preds = %i156, %i155, %i152, %i149, %i148, %i147, %i146, %i134, %i131, %i128, %i127, %i124, %i119, %i117, %i116, %i115, %i114
  ret i64 0

cont:                                             ; preds = %i114
  br label %i115

cont4:                                            ; preds = %i115
  br label %i116

cont8:                                            ; preds = %i116
  br label %i117

cont12:                                           ; preds = %i117
  br label %i118

cont15:                                           ; preds = %i119
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @move_right.16(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i120

cont19:                                           ; preds = %i124
  %a0.v20 = load i64, ptr %a0, align 8
  %call21 = call i64 @move_right.16(ptr %0, i64 %a0.v20)
  store i64 %call21, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i125

cont26:                                           ; preds = %i127
  br label %i128

cont30:                                           ; preds = %i128
  br label %i129

cont34:                                           ; preds = %i131
  br label %i132

cont37:                                           ; preds = %i134
  %a0.v38 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call39 = call i64 @"$list_map.12"(ptr %0, i64 %a0.v38, i64 %a1.v)
  store i64 %call39, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i135

cont45:                                           ; preds = %i146
  br label %i147

cont49:                                           ; preds = %i147
  br label %i148

cont53:                                           ; preds = %i148
  br label %i149

cont57:                                           ; preds = %i149
  br label %i150

cont60:                                           ; preds = %i152
  %a0.v61 = load i64, ptr %a0, align 8
  %a1.v62 = load i64, ptr %a1, align 8
  %call63 = call i64 @"$eq0.0"(ptr %0, i64 %a0.v61, i64 %a1.v62)
  store i64 %call63, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i153

cont68:                                           ; preds = %i155
  br label %i156

cont72:                                           ; preds = %i156
  br label %i157
}

define private i64 @"$eq0.0"(ptr %0, i64 %1, i64 %2) {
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
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r6.v = load i64, ptr %r6, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r6.v)
  store i64 %head1, ptr %r5, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i7:                                               ; preds = %cont4
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i43, label %i9

i9:                                               ; preds = %i8
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r8, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r8.v = load i64, ptr %r8, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r8.v)
  store i64 %tail, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i11:                                              ; preds = %cont8
  %r1.v9 = load i64, ptr %r1, align 8
  store i64 %r1.v9, ptr %r10, align 8
  br label %i12

i12:                                              ; preds = %i11
  %r10.v = load i64, ptr %r10, align 8
  %tail10 = call i64 @rt_tail(ptr %0, i64 %r10.v)
  store i64 %tail10, ptr %r9, align 8
  %guard11 = call i64 @rt_faulted(ptr %0)
  %trip12 = icmp ne i64 %guard11, 0
  br i1 %trip12, label %exit, label %cont13

i13:                                              ; preds = %cont13
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r13, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r13.v = load i64, ptr %r13, align 8
  %head14 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head14, ptr %r12, align 8
  %guard15 = call i64 @rt_faulted(ptr %0)
  %trip16 = icmp ne i64 %guard15, 0
  br i1 %trip16, label %exit, label %cont17

i15:                                              ; preds = %cont17
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %r15, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r15.v = load i64, ptr %r15, align 8
  %head18 = call i64 @rt_head(ptr %0, i64 %r15.v)
  store i64 %head18, ptr %r14, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i17:                                              ; preds = %cont21
  %r12.v = load i64, ptr %r12, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cmp22 = icmp eq i64 %r12.v, %r14.v
  %cmpw23 = zext i1 %cmp22 to i64
  store i64 %cmpw23, ptr %r11, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r11.v = load i64, ptr %r11, align 8
  %jz24 = icmp eq i64 %r11.v, 0
  br i1 %jz24, label %i41, label %i19

i19:                                              ; preds = %i18
  %r7.v25 = load i64, ptr %r7, align 8
  store i64 %r7.v25, ptr %r17, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r17.v = load i64, ptr %r17, align 8
  %tail26 = call i64 @rt_tail(ptr %0, i64 %r17.v)
  store i64 %tail26, ptr %r16, align 8
  %guard27 = call i64 @rt_faulted(ptr %0)
  %trip28 = icmp ne i64 %guard27, 0
  br i1 %trip28, label %exit, label %cont29

i21:                                              ; preds = %cont29
  %r9.v30 = load i64, ptr %r9, align 8
  store i64 %r9.v30, ptr %r19, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r19.v = load i64, ptr %r19, align 8
  %tail31 = call i64 @rt_tail(ptr %0, i64 %r19.v)
  store i64 %tail31, ptr %r18, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i23:                                              ; preds = %cont34
  %r16.v = load i64, ptr %r16, align 8
  store i64 %r16.v, ptr %r22, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r22.v = load i64, ptr %r22, align 8
  %head35 = call i64 @rt_head(ptr %0, i64 %r22.v)
  store i64 %head35, ptr %r21, align 8
  %guard36 = call i64 @rt_faulted(ptr %0)
  %trip37 = icmp ne i64 %guard36, 0
  br i1 %trip37, label %exit, label %cont38

i25:                                              ; preds = %cont38
  %r18.v = load i64, ptr %r18, align 8
  store i64 %r18.v, ptr %r24, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r24.v = load i64, ptr %r24, align 8
  %head39 = call i64 @rt_head(ptr %0, i64 %r24.v)
  store i64 %head39, ptr %r23, align 8
  %guard40 = call i64 @rt_faulted(ptr %0)
  %trip41 = icmp ne i64 %guard40, 0
  br i1 %trip41, label %exit, label %cont42

i27:                                              ; preds = %cont42
  %r21.v = load i64, ptr %r21, align 8
  %r23.v = load i64, ptr %r23, align 8
  %cmp43 = icmp eq i64 %r21.v, %r23.v
  %cmpw44 = zext i1 %cmp43 to i64
  store i64 %cmpw44, ptr %r20, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r20.v = load i64, ptr %r20, align 8
  %jz45 = icmp eq i64 %r20.v, 0
  br i1 %jz45, label %i39, label %i29

i29:                                              ; preds = %i28
  %r16.v46 = load i64, ptr %r16, align 8
  store i64 %r16.v46, ptr %r26, align 8
  br label %i30

i30:                                              ; preds = %i29
  %r26.v = load i64, ptr %r26, align 8
  %tail47 = call i64 @rt_tail(ptr %0, i64 %r26.v)
  store i64 %tail47, ptr %r25, align 8
  %guard48 = call i64 @rt_faulted(ptr %0)
  %trip49 = icmp ne i64 %guard48, 0
  br i1 %trip49, label %exit, label %cont50

i31:                                              ; preds = %cont50
  %r18.v51 = load i64, ptr %r18, align 8
  store i64 %r18.v51, ptr %r28, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r28.v = load i64, ptr %r28, align 8
  %tail52 = call i64 @rt_tail(ptr %0, i64 %r28.v)
  store i64 %tail52, ptr %r27, align 8
  %guard53 = call i64 @rt_faulted(ptr %0)
  %trip54 = icmp ne i64 %guard53, 0
  br i1 %trip54, label %exit, label %cont55

i33:                                              ; preds = %cont55
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r30, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r30.v = load i64, ptr %r30, align 8
  %head56 = call i64 @rt_head(ptr %0, i64 %r30.v)
  store i64 %head56, ptr %r29, align 8
  %guard57 = call i64 @rt_faulted(ptr %0)
  %trip58 = icmp ne i64 %guard57, 0
  br i1 %trip58, label %exit, label %cont59

i35:                                              ; preds = %cont59
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %r32, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r32.v = load i64, ptr %r32, align 8
  %head60 = call i64 @rt_head(ptr %0, i64 %r32.v)
  store i64 %head60, ptr %r31, align 8
  %guard61 = call i64 @rt_faulted(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i37:                                              ; preds = %cont63
  %r29.v = load i64, ptr %r29, align 8
  %r31.v = load i64, ptr %r31, align 8
  %cmp64 = icmp eq i64 %r29.v, %r31.v
  %cmpw65 = zext i1 %cmp64 to i64
  store i64 %cmpw65, ptr %rr, align 8
  br label %i38

i38:                                              ; preds = %i37
  br label %i40

i39:                                              ; preds = %i28
  store i64 0, ptr %rr, align 8
  br label %i40

i40:                                              ; preds = %i39, %i38
  br label %i42

i41:                                              ; preds = %i18
  store i64 0, ptr %rr, align 8
  br label %i42

i42:                                              ; preds = %i41, %i40
  br label %i44

i43:                                              ; preds = %i8
  store i64 0, ptr %rr, align 8
  br label %i44

i44:                                              ; preds = %i43, %i42
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i36, %i34, %i32, %i30, %i26, %i24, %i22, %i20, %i16, %i14, %i12, %i10, %i6, %i4
  ret i64 0

cont:                                             ; preds = %i4
  br label %i5

cont4:                                            ; preds = %i6
  br label %i7

cont8:                                            ; preds = %i10
  br label %i11

cont13:                                           ; preds = %i12
  br label %i13

cont17:                                           ; preds = %i14
  br label %i15

cont21:                                           ; preds = %i16
  br label %i17

cont29:                                           ; preds = %i20
  br label %i21

cont34:                                           ; preds = %i22
  br label %i23

cont38:                                           ; preds = %i24
  br label %i25

cont42:                                           ; preds = %i26
  br label %i27

cont50:                                           ; preds = %i30
  br label %i31

cont55:                                           ; preds = %i32
  br label %i33

cont59:                                           ; preds = %i34
  br label %i35

cont63:                                           ; preds = %i36
  br label %i37
}

define private i64 @"$apply1.8"(ptr %0, i64 %1, i64 %2) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i46

i46:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i47

i47:                                              ; preds = %i46
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i49

i49:                                              ; preds = %i48
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i50:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i57, label %i53

i53:                                              ; preds = %i52
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r7.v = load i64, ptr %r7, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head1, ptr %rr, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i56:                                              ; preds = %cont4
  br label %i59

i57:                                              ; preds = %i52
  store i64 0, ptr %r8, align 8
  br label %i58

i58:                                              ; preds = %i57
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %rr, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i59:                                              ; preds = %cont8, %i56
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i58, %i55, %i49
  ret i64 0

cont:                                             ; preds = %i49
  br label %i50

cont4:                                            ; preds = %i55
  br label %i56

cont8:                                            ; preds = %i58
  br label %i59
}

define private i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) {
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
  br label %i61

i61:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i65

i65:                                              ; preds = %i64
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i68, label %i66

i66:                                              ; preds = %i65
  store i64 0, ptr %rr, align 8
  br label %i67

i67:                                              ; preds = %i66
  br label %i83

i68:                                              ; preds = %i65
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i71:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i72

i72:                                              ; preds = %i71
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i73

i73:                                              ; preds = %i72
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i74:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i75

i75:                                              ; preds = %i74
  %r0.v7 = load i64, ptr %r0, align 8
  store i64 %r0.v7, ptr %r11, align 8
  br label %i76

i76:                                              ; preds = %i75
  %r11.v = load i64, ptr %r11, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r11.v)
  store i64 %tail, ptr %r9, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i77:                                              ; preds = %cont10
  %r1.v11 = load i64, ptr %r1, align 8
  store i64 %r1.v11, ptr %r10, align 8
  br label %i78

i78:                                              ; preds = %i77
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard12 = call i64 @rt_enter(ptr %0)
  %trip13 = icmp ne i64 %guard12, 0
  br i1 %trip13, label %exit, label %cont14

i81:                                              ; preds = %cont14
  %rr.v18 = load i64, ptr %rr, align 8
  store i64 %rr.v18, ptr %r8, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r4.v = load i64, ptr %r4, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r8.v)
  store i64 %cons, ptr %rr, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i83:                                              ; preds = %cont21, %i67
  %rr.v22 = load i64, ptr %rr, align 8
  ret i64 %rr.v22

exit:                                             ; preds = %i82, %i80, %i76, %i73, %i70
  ret i64 0

cont:                                             ; preds = %i70
  br label %i71

cont4:                                            ; preds = %i73
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.8"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i74

cont10:                                           ; preds = %i76
  br label %i77

cont14:                                           ; preds = %i80
  %a0.v15 = load i64, ptr %a0, align 8
  %a1.v16 = load i64, ptr %a1, align 8
  %call17 = call i64 @"$list_map.12"(ptr %0, i64 %a0.v15, i64 %a1.v16)
  store i64 %call17, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i81

cont21:                                           ; preds = %i82
  br label %i83
}

define private i64 @move_right.16(ptr %0, i64 %1) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i85

i85:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i86

i86:                                              ; preds = %i85
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i87

i87:                                              ; preds = %i86
  %r3.v = load i64, ptr %r3, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r3.v)
  store i64 %head, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i88:                                              ; preds = %cont
  store i64 2, ptr %r4, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r2.v = load i64, ptr %r2, align 8
  %r4.v = load i64, ptr %r4, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r4.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

i90:                                              ; preds = %cont1
  %r0.v3 = load i64, ptr %r0, align 8
  store i64 %r0.v3, ptr %r5, align 8
  br label %i91

i91:                                              ; preds = %i90
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %r7, align 8
  br label %i92

i92:                                              ; preds = %i91
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i93:                                              ; preds = %cont6
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r9, align 8
  br label %i94

i94:                                              ; preds = %i93
  %r9.v = load i64, ptr %r9, align 8
  %tail7 = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail7, ptr %r8, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i95:                                              ; preds = %cont10
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r10, align 8
  br label %i96

i96:                                              ; preds = %i95
  %r6.v11 = load i64, ptr %r6, align 8
  store i64 %r6.v11, ptr %r13, align 8
  br label %i97

i97:                                              ; preds = %i96
  %r13.v = load i64, ptr %r13, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head12, ptr %r12, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i98:                                              ; preds = %cont15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r16, align 8
  br label %i99

i99:                                              ; preds = %i98
  %r16.v = load i64, ptr %r16, align 8
  %head16 = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head16, ptr %r15, align 8
  %guard17 = call i64 @rt_faulted(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i100:                                             ; preds = %cont19
  %r8.v20 = load i64, ptr %r8, align 8
  store i64 %r8.v20, ptr %r20, align 8
  br label %i101

i101:                                             ; preds = %i100
  %r20.v = load i64, ptr %r20, align 8
  %tail21 = call i64 @rt_tail(ptr %0, i64 %r20.v)
  store i64 %tail21, ptr %r19, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i102:                                             ; preds = %cont24
  %r19.v = load i64, ptr %r19, align 8
  %head25 = call i64 @rt_head(ptr %0, i64 %r19.v)
  store i64 %head25, ptr %r18, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i103:                                             ; preds = %cont28
  store i64 0, ptr %r21, align 8
  br label %i104

i104:                                             ; preds = %i103
  %r18.v = load i64, ptr %r18, align 8
  %r21.v = load i64, ptr %r21, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r18.v, i64 %r21.v)
  store i64 %cons, ptr %r17, align 8
  %guard29 = call i64 @rt_faulted(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i105:                                             ; preds = %cont31
  %r15.v = load i64, ptr %r15, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons32 = call i64 @rt_cons(ptr %0, i64 %r15.v, i64 %r17.v)
  store i64 %cons32, ptr %r14, align 8
  %guard33 = call i64 @rt_faulted(ptr %0)
  %trip34 = icmp ne i64 %guard33, 0
  br i1 %trip34, label %exit, label %cont35

i106:                                             ; preds = %cont35
  %r12.v = load i64, ptr %r12, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cons36 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r14.v)
  store i64 %cons36, ptr %r11, align 8
  %guard37 = call i64 @rt_faulted(ptr %0)
  %trip38 = icmp ne i64 %guard37, 0
  br i1 %trip38, label %exit, label %cont39

i107:                                             ; preds = %cont39
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons40 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons40, ptr %rr, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i108:                                             ; preds = %cont43
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i107, %i106, %i105, %i104, %i102, %i101, %i99, %i97, %i94, %i92, %trap, %i87
  ret i64 0

cont:                                             ; preds = %i87
  br label %i88

trap:                                             ; preds = %i89
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont1:                                            ; preds = %i89
  store i64 %res, ptr %r1, align 8
  br label %i90

cont6:                                            ; preds = %i92
  br label %i93

cont10:                                           ; preds = %i94
  br label %i95

cont15:                                           ; preds = %i97
  br label %i98

cont19:                                           ; preds = %i99
  br label %i100

cont24:                                           ; preds = %i101
  br label %i102

cont28:                                           ; preds = %i102
  br label %i103

cont31:                                           ; preds = %i104
  br label %i105

cont35:                                           ; preds = %i105
  br label %i106

cont39:                                           ; preds = %i106
  br label %i107

cont43:                                           ; preds = %i107
  br label %i108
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i45

i45:                                              ; preds = %i0
  br label %i60

i60:                                              ; preds = %i45
  br label %i84

i84:                                              ; preds = %i60
  br label %i109

i109:                                             ; preds = %i84
  store i64 0, ptr %r2, align 8
  br label %i110

i110:                                             ; preds = %i109
  store i64 0, ptr %r4, align 8
  br label %i111

i111:                                             ; preds = %i110
  store i64 2, ptr %r6, align 8
  br label %i112

i112:                                             ; preds = %i111
  store i64 3, ptr %r8, align 8
  br label %i113

i113:                                             ; preds = %i112
  store i64 0, ptr %r9, align 8
  br label %i114

i114:                                             ; preds = %i113
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons, ptr %r7, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i115:                                             ; preds = %cont
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons1, ptr %r5, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i116:                                             ; preds = %cont4
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons5, ptr %r3, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i117:                                             ; preds = %cont8
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons9, ptr %r1, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i118:                                             ; preds = %cont12
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i119

i119:                                             ; preds = %i118
  %guard13 = call i64 @rt_enter(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i120:                                             ; preds = %cont15
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i121

i121:                                             ; preds = %i120
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r13, align 8
  br label %i122

i122:                                             ; preds = %i121
  %r0.v16 = load i64, ptr %r0, align 8
  store i64 %r0.v16, ptr %r16, align 8
  br label %i123

i123:                                             ; preds = %i122
  %r16.v = load i64, ptr %r16, align 8
  store i64 %r16.v, ptr %a0, align 8
  br label %i124

i124:                                             ; preds = %i123
  %guard17 = call i64 @rt_enter(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i125:                                             ; preds = %cont19
  %rr.v22 = load i64, ptr %rr, align 8
  store i64 %rr.v22, ptr %r15, align 8
  br label %i126

i126:                                             ; preds = %i125
  store i64 0, ptr %r17, align 8
  br label %i127

i127:                                             ; preds = %i126
  %r15.v = load i64, ptr %r15, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons23 = call i64 @rt_cons(ptr %0, i64 %r15.v, i64 %r17.v)
  store i64 %cons23, ptr %r14, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i128:                                             ; preds = %cont26
  %r13.v = load i64, ptr %r13, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cons27 = call i64 @rt_cons(ptr %0, i64 %r13.v, i64 %r14.v)
  store i64 %cons27, ptr %r11, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i129:                                             ; preds = %cont30
  store i64 0, ptr %r18, align 8
  br label %i130

i130:                                             ; preds = %i129
  store i64 0, ptr %r19, align 8
  br label %i131

i131:                                             ; preds = %i130
  %r18.v = load i64, ptr %r18, align 8
  %r19.v = load i64, ptr %r19, align 8
  %cons31 = call i64 @rt_cons(ptr %0, i64 %r18.v, i64 %r19.v)
  store i64 %cons31, ptr %r12, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i132:                                             ; preds = %cont34
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a0, align 8
  br label %i133

i133:                                             ; preds = %i132
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %a1, align 8
  br label %i134

i134:                                             ; preds = %i133
  %guard35 = call i64 @rt_enter(ptr %0)
  %trip36 = icmp ne i64 %guard35, 0
  br i1 %trip36, label %exit, label %cont37

i135:                                             ; preds = %cont37
  %rr.v40 = load i64, ptr %rr, align 8
  store i64 %rr.v40, ptr %r10, align 8
  br label %i136

i136:                                             ; preds = %i135
  %r0.v41 = load i64, ptr %r0, align 8
  store i64 %r0.v41, ptr %r22, align 8
  br label %i137

i137:                                             ; preds = %i136
  store i64 2, ptr %r24, align 8
  br label %i138

i138:                                             ; preds = %i137
  store i64 3, ptr %r25, align 8
  br label %i139

i139:                                             ; preds = %i138
  store i64 2, ptr %r26, align 8
  br label %i140

i140:                                             ; preds = %i139
  store i64 0, ptr %r27, align 8
  br label %i141

i141:                                             ; preds = %i140
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %r28, align 8
  br label %i142

i142:                                             ; preds = %i141
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %r30, align 8
  br label %i143

i143:                                             ; preds = %i142
  %r24.v = load i64, ptr %r24, align 8
  store i64 %r24.v, ptr %r32, align 8
  br label %i144

i144:                                             ; preds = %i143
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r34, align 8
  br label %i145

i145:                                             ; preds = %i144
  store i64 0, ptr %r35, align 8
  br label %i146

i146:                                             ; preds = %i145
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons42 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons42, ptr %r33, align 8
  %guard43 = call i64 @rt_faulted(ptr %0)
  %trip44 = icmp ne i64 %guard43, 0
  br i1 %trip44, label %exit, label %cont45

i147:                                             ; preds = %cont45
  %r32.v = load i64, ptr %r32, align 8
  %r33.v = load i64, ptr %r33, align 8
  %cons46 = call i64 @rt_cons(ptr %0, i64 %r32.v, i64 %r33.v)
  store i64 %cons46, ptr %r31, align 8
  %guard47 = call i64 @rt_faulted(ptr %0)
  %trip48 = icmp ne i64 %guard47, 0
  br i1 %trip48, label %exit, label %cont49

i148:                                             ; preds = %cont49
  %r30.v = load i64, ptr %r30, align 8
  %r31.v = load i64, ptr %r31, align 8
  %cons50 = call i64 @rt_cons(ptr %0, i64 %r30.v, i64 %r31.v)
  store i64 %cons50, ptr %r29, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i149:                                             ; preds = %cont53
  %r28.v = load i64, ptr %r28, align 8
  %r29.v = load i64, ptr %r29, align 8
  %cons54 = call i64 @rt_cons(ptr %0, i64 %r28.v, i64 %r29.v)
  store i64 %cons54, ptr %r23, align 8
  %guard55 = call i64 @rt_faulted(ptr %0)
  %trip56 = icmp ne i64 %guard55, 0
  br i1 %trip56, label %exit, label %cont57

i150:                                             ; preds = %cont57
  %r22.v = load i64, ptr %r22, align 8
  store i64 %r22.v, ptr %a0, align 8
  br label %i151

i151:                                             ; preds = %i150
  %r23.v = load i64, ptr %r23, align 8
  store i64 %r23.v, ptr %a1, align 8
  br label %i152

i152:                                             ; preds = %i151
  %guard58 = call i64 @rt_enter(ptr %0)
  %trip59 = icmp ne i64 %guard58, 0
  br i1 %trip59, label %exit, label %cont60

i153:                                             ; preds = %cont60
  %rr.v64 = load i64, ptr %rr, align 8
  store i64 %rr.v64, ptr %r21, align 8
  br label %i154

i154:                                             ; preds = %i153
  store i64 0, ptr %r36, align 8
  br label %i155

i155:                                             ; preds = %i154
  %r21.v = load i64, ptr %r21, align 8
  %r36.v = load i64, ptr %r36, align 8
  %cons65 = call i64 @rt_cons(ptr %0, i64 %r21.v, i64 %r36.v)
  store i64 %cons65, ptr %r20, align 8
  %guard66 = call i64 @rt_faulted(ptr %0)
  %trip67 = icmp ne i64 %guard66, 0
  br i1 %trip67, label %exit, label %cont68

i156:                                             ; preds = %cont68
  %r10.v = load i64, ptr %r10, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cons69 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r20.v)
  store i64 %cons69, ptr %rr, align 8
  %guard70 = call i64 @rt_faulted(ptr %0)
  %trip71 = icmp ne i64 %guard70, 0
  br i1 %trip71, label %exit, label %cont72

i157:                                             ; preds = %cont72
  %rr.v73 = load i64, ptr %rr, align 8
  ret i64 %rr.v73

exit:                                             ; preds = %i156, %i155, %i152, %i149, %i148, %i147, %i146, %i134, %i131, %i128, %i127, %i124, %i119, %i117, %i116, %i115, %i114
  ret i64 0

cont:                                             ; preds = %i114
  br label %i115

cont4:                                            ; preds = %i115
  br label %i116

cont8:                                            ; preds = %i116
  br label %i117

cont12:                                           ; preds = %i117
  br label %i118

cont15:                                           ; preds = %i119
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @move_right.16(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i120

cont19:                                           ; preds = %i124
  %a0.v20 = load i64, ptr %a0, align 8
  %call21 = call i64 @move_right.16(ptr %0, i64 %a0.v20)
  store i64 %call21, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i125

cont26:                                           ; preds = %i127
  br label %i128

cont30:                                           ; preds = %i128
  br label %i129

cont34:                                           ; preds = %i131
  br label %i132

cont37:                                           ; preds = %i134
  %a0.v38 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call39 = call i64 @"$list_map.12"(ptr %0, i64 %a0.v38, i64 %a1.v)
  store i64 %call39, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i135

cont45:                                           ; preds = %i146
  br label %i147

cont49:                                           ; preds = %i147
  br label %i148

cont53:                                           ; preds = %i148
  br label %i149

cont57:                                           ; preds = %i149
  br label %i150

cont60:                                           ; preds = %i152
  %a0.v61 = load i64, ptr %a0, align 8
  %a1.v62 = load i64, ptr %a1, align 8
  %call63 = call i64 @"$eq0.0"(ptr %0, i64 %a0.v61, i64 %a1.v62)
  store i64 %call63, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i153

cont68:                                           ; preds = %i155
  br label %i156

cont72:                                           ; preds = %i156
  br label %i157
}

; Function Attrs: optsize
define private i64 @"$eq0.0"(ptr %0, i64 %1, i64 %2) #1 {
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
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r6.v = load i64, ptr %r6, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r6.v)
  store i64 %head1, ptr %r5, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i7:                                               ; preds = %cont4
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i43, label %i9

i9:                                               ; preds = %i8
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r8, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r8.v = load i64, ptr %r8, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r8.v)
  store i64 %tail, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i11:                                              ; preds = %cont8
  %r1.v9 = load i64, ptr %r1, align 8
  store i64 %r1.v9, ptr %r10, align 8
  br label %i12

i12:                                              ; preds = %i11
  %r10.v = load i64, ptr %r10, align 8
  %tail10 = call i64 @rt_tail(ptr %0, i64 %r10.v)
  store i64 %tail10, ptr %r9, align 8
  %guard11 = call i64 @rt_faulted(ptr %0)
  %trip12 = icmp ne i64 %guard11, 0
  br i1 %trip12, label %exit, label %cont13

i13:                                              ; preds = %cont13
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r13, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r13.v = load i64, ptr %r13, align 8
  %head14 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head14, ptr %r12, align 8
  %guard15 = call i64 @rt_faulted(ptr %0)
  %trip16 = icmp ne i64 %guard15, 0
  br i1 %trip16, label %exit, label %cont17

i15:                                              ; preds = %cont17
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %r15, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r15.v = load i64, ptr %r15, align 8
  %head18 = call i64 @rt_head(ptr %0, i64 %r15.v)
  store i64 %head18, ptr %r14, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i17:                                              ; preds = %cont21
  %r12.v = load i64, ptr %r12, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cmp22 = icmp eq i64 %r12.v, %r14.v
  %cmpw23 = zext i1 %cmp22 to i64
  store i64 %cmpw23, ptr %r11, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r11.v = load i64, ptr %r11, align 8
  %jz24 = icmp eq i64 %r11.v, 0
  br i1 %jz24, label %i41, label %i19

i19:                                              ; preds = %i18
  %r7.v25 = load i64, ptr %r7, align 8
  store i64 %r7.v25, ptr %r17, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r17.v = load i64, ptr %r17, align 8
  %tail26 = call i64 @rt_tail(ptr %0, i64 %r17.v)
  store i64 %tail26, ptr %r16, align 8
  %guard27 = call i64 @rt_faulted(ptr %0)
  %trip28 = icmp ne i64 %guard27, 0
  br i1 %trip28, label %exit, label %cont29

i21:                                              ; preds = %cont29
  %r9.v30 = load i64, ptr %r9, align 8
  store i64 %r9.v30, ptr %r19, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r19.v = load i64, ptr %r19, align 8
  %tail31 = call i64 @rt_tail(ptr %0, i64 %r19.v)
  store i64 %tail31, ptr %r18, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i23:                                              ; preds = %cont34
  %r16.v = load i64, ptr %r16, align 8
  store i64 %r16.v, ptr %r22, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r22.v = load i64, ptr %r22, align 8
  %head35 = call i64 @rt_head(ptr %0, i64 %r22.v)
  store i64 %head35, ptr %r21, align 8
  %guard36 = call i64 @rt_faulted(ptr %0)
  %trip37 = icmp ne i64 %guard36, 0
  br i1 %trip37, label %exit, label %cont38

i25:                                              ; preds = %cont38
  %r18.v = load i64, ptr %r18, align 8
  store i64 %r18.v, ptr %r24, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r24.v = load i64, ptr %r24, align 8
  %head39 = call i64 @rt_head(ptr %0, i64 %r24.v)
  store i64 %head39, ptr %r23, align 8
  %guard40 = call i64 @rt_faulted(ptr %0)
  %trip41 = icmp ne i64 %guard40, 0
  br i1 %trip41, label %exit, label %cont42

i27:                                              ; preds = %cont42
  %r21.v = load i64, ptr %r21, align 8
  %r23.v = load i64, ptr %r23, align 8
  %cmp43 = icmp eq i64 %r21.v, %r23.v
  %cmpw44 = zext i1 %cmp43 to i64
  store i64 %cmpw44, ptr %r20, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r20.v = load i64, ptr %r20, align 8
  %jz45 = icmp eq i64 %r20.v, 0
  br i1 %jz45, label %i39, label %i29

i29:                                              ; preds = %i28
  %r16.v46 = load i64, ptr %r16, align 8
  store i64 %r16.v46, ptr %r26, align 8
  br label %i30

i30:                                              ; preds = %i29
  %r26.v = load i64, ptr %r26, align 8
  %tail47 = call i64 @rt_tail(ptr %0, i64 %r26.v)
  store i64 %tail47, ptr %r25, align 8
  %guard48 = call i64 @rt_faulted(ptr %0)
  %trip49 = icmp ne i64 %guard48, 0
  br i1 %trip49, label %exit, label %cont50

i31:                                              ; preds = %cont50
  %r18.v51 = load i64, ptr %r18, align 8
  store i64 %r18.v51, ptr %r28, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r28.v = load i64, ptr %r28, align 8
  %tail52 = call i64 @rt_tail(ptr %0, i64 %r28.v)
  store i64 %tail52, ptr %r27, align 8
  %guard53 = call i64 @rt_faulted(ptr %0)
  %trip54 = icmp ne i64 %guard53, 0
  br i1 %trip54, label %exit, label %cont55

i33:                                              ; preds = %cont55
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r30, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r30.v = load i64, ptr %r30, align 8
  %head56 = call i64 @rt_head(ptr %0, i64 %r30.v)
  store i64 %head56, ptr %r29, align 8
  %guard57 = call i64 @rt_faulted(ptr %0)
  %trip58 = icmp ne i64 %guard57, 0
  br i1 %trip58, label %exit, label %cont59

i35:                                              ; preds = %cont59
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %r32, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r32.v = load i64, ptr %r32, align 8
  %head60 = call i64 @rt_head(ptr %0, i64 %r32.v)
  store i64 %head60, ptr %r31, align 8
  %guard61 = call i64 @rt_faulted(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i37:                                              ; preds = %cont63
  %r29.v = load i64, ptr %r29, align 8
  %r31.v = load i64, ptr %r31, align 8
  %cmp64 = icmp eq i64 %r29.v, %r31.v
  %cmpw65 = zext i1 %cmp64 to i64
  store i64 %cmpw65, ptr %rr, align 8
  br label %i38

i38:                                              ; preds = %i37
  br label %i40

i39:                                              ; preds = %i28
  store i64 0, ptr %rr, align 8
  br label %i40

i40:                                              ; preds = %i39, %i38
  br label %i42

i41:                                              ; preds = %i18
  store i64 0, ptr %rr, align 8
  br label %i42

i42:                                              ; preds = %i41, %i40
  br label %i44

i43:                                              ; preds = %i8
  store i64 0, ptr %rr, align 8
  br label %i44

i44:                                              ; preds = %i43, %i42
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i36, %i34, %i32, %i30, %i26, %i24, %i22, %i20, %i16, %i14, %i12, %i10, %i6, %i4
  ret i64 0

cont:                                             ; preds = %i4
  br label %i5

cont4:                                            ; preds = %i6
  br label %i7

cont8:                                            ; preds = %i10
  br label %i11

cont13:                                           ; preds = %i12
  br label %i13

cont17:                                           ; preds = %i14
  br label %i15

cont21:                                           ; preds = %i16
  br label %i17

cont29:                                           ; preds = %i20
  br label %i21

cont34:                                           ; preds = %i22
  br label %i23

cont38:                                           ; preds = %i24
  br label %i25

cont42:                                           ; preds = %i26
  br label %i27

cont50:                                           ; preds = %i30
  br label %i31

cont55:                                           ; preds = %i32
  br label %i33

cont59:                                           ; preds = %i34
  br label %i35

cont63:                                           ; preds = %i36
  br label %i37
}

; Function Attrs: optsize
define private i64 @"$apply1.8"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i46

i46:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i47

i47:                                              ; preds = %i46
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i49

i49:                                              ; preds = %i48
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i50:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i57, label %i53

i53:                                              ; preds = %i52
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r7.v = load i64, ptr %r7, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head1, ptr %rr, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i56:                                              ; preds = %cont4
  br label %i59

i57:                                              ; preds = %i52
  store i64 0, ptr %r8, align 8
  br label %i58

i58:                                              ; preds = %i57
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %rr, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i59:                                              ; preds = %cont8, %i56
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i58, %i55, %i49
  ret i64 0

cont:                                             ; preds = %i49
  br label %i50

cont4:                                            ; preds = %i55
  br label %i56

cont8:                                            ; preds = %i58
  br label %i59
}

; Function Attrs: optsize
define private i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) #1 {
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
  br label %i61

i61:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i65

i65:                                              ; preds = %i64
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i68, label %i66

i66:                                              ; preds = %i65
  store i64 0, ptr %rr, align 8
  br label %i67

i67:                                              ; preds = %i66
  br label %i83

i68:                                              ; preds = %i65
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i71:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i72

i72:                                              ; preds = %i71
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i73

i73:                                              ; preds = %i72
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i74:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i75

i75:                                              ; preds = %i74
  %r0.v7 = load i64, ptr %r0, align 8
  store i64 %r0.v7, ptr %r11, align 8
  br label %i76

i76:                                              ; preds = %i75
  %r11.v = load i64, ptr %r11, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r11.v)
  store i64 %tail, ptr %r9, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i77:                                              ; preds = %cont10
  %r1.v11 = load i64, ptr %r1, align 8
  store i64 %r1.v11, ptr %r10, align 8
  br label %i78

i78:                                              ; preds = %i77
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard12 = call i64 @rt_enter(ptr %0)
  %trip13 = icmp ne i64 %guard12, 0
  br i1 %trip13, label %exit, label %cont14

i81:                                              ; preds = %cont14
  %rr.v18 = load i64, ptr %rr, align 8
  store i64 %rr.v18, ptr %r8, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r4.v = load i64, ptr %r4, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r8.v)
  store i64 %cons, ptr %rr, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i83:                                              ; preds = %cont21, %i67
  %rr.v22 = load i64, ptr %rr, align 8
  ret i64 %rr.v22

exit:                                             ; preds = %i82, %i80, %i76, %i73, %i70
  ret i64 0

cont:                                             ; preds = %i70
  br label %i71

cont4:                                            ; preds = %i73
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.8"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i74

cont10:                                           ; preds = %i76
  br label %i77

cont14:                                           ; preds = %i80
  %a0.v15 = load i64, ptr %a0, align 8
  %a1.v16 = load i64, ptr %a1, align 8
  %call17 = call i64 @"$list_map.12"(ptr %0, i64 %a0.v15, i64 %a1.v16)
  store i64 %call17, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i81

cont21:                                           ; preds = %i82
  br label %i83
}

; Function Attrs: optsize
define private i64 @move_right.16(ptr %0, i64 %1) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i85

i85:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i86

i86:                                              ; preds = %i85
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i87

i87:                                              ; preds = %i86
  %r3.v = load i64, ptr %r3, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r3.v)
  store i64 %head, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i88:                                              ; preds = %cont
  store i64 2, ptr %r4, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r2.v = load i64, ptr %r2, align 8
  %r4.v = load i64, ptr %r4, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r4.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

i90:                                              ; preds = %cont1
  %r0.v3 = load i64, ptr %r0, align 8
  store i64 %r0.v3, ptr %r5, align 8
  br label %i91

i91:                                              ; preds = %i90
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %r7, align 8
  br label %i92

i92:                                              ; preds = %i91
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i93:                                              ; preds = %cont6
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r9, align 8
  br label %i94

i94:                                              ; preds = %i93
  %r9.v = load i64, ptr %r9, align 8
  %tail7 = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail7, ptr %r8, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i95:                                              ; preds = %cont10
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r10, align 8
  br label %i96

i96:                                              ; preds = %i95
  %r6.v11 = load i64, ptr %r6, align 8
  store i64 %r6.v11, ptr %r13, align 8
  br label %i97

i97:                                              ; preds = %i96
  %r13.v = load i64, ptr %r13, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head12, ptr %r12, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i98:                                              ; preds = %cont15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r16, align 8
  br label %i99

i99:                                              ; preds = %i98
  %r16.v = load i64, ptr %r16, align 8
  %head16 = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head16, ptr %r15, align 8
  %guard17 = call i64 @rt_faulted(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i100:                                             ; preds = %cont19
  %r8.v20 = load i64, ptr %r8, align 8
  store i64 %r8.v20, ptr %r20, align 8
  br label %i101

i101:                                             ; preds = %i100
  %r20.v = load i64, ptr %r20, align 8
  %tail21 = call i64 @rt_tail(ptr %0, i64 %r20.v)
  store i64 %tail21, ptr %r19, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i102:                                             ; preds = %cont24
  %r19.v = load i64, ptr %r19, align 8
  %head25 = call i64 @rt_head(ptr %0, i64 %r19.v)
  store i64 %head25, ptr %r18, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i103:                                             ; preds = %cont28
  store i64 0, ptr %r21, align 8
  br label %i104

i104:                                             ; preds = %i103
  %r18.v = load i64, ptr %r18, align 8
  %r21.v = load i64, ptr %r21, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r18.v, i64 %r21.v)
  store i64 %cons, ptr %r17, align 8
  %guard29 = call i64 @rt_faulted(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i105:                                             ; preds = %cont31
  %r15.v = load i64, ptr %r15, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons32 = call i64 @rt_cons(ptr %0, i64 %r15.v, i64 %r17.v)
  store i64 %cons32, ptr %r14, align 8
  %guard33 = call i64 @rt_faulted(ptr %0)
  %trip34 = icmp ne i64 %guard33, 0
  br i1 %trip34, label %exit, label %cont35

i106:                                             ; preds = %cont35
  %r12.v = load i64, ptr %r12, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cons36 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r14.v)
  store i64 %cons36, ptr %r11, align 8
  %guard37 = call i64 @rt_faulted(ptr %0)
  %trip38 = icmp ne i64 %guard37, 0
  br i1 %trip38, label %exit, label %cont39

i107:                                             ; preds = %cont39
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons40 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons40, ptr %rr, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i108:                                             ; preds = %cont43
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i107, %i106, %i105, %i104, %i102, %i101, %i99, %i97, %i94, %i92, %trap, %i87
  ret i64 0

cont:                                             ; preds = %i87
  br label %i88

trap:                                             ; preds = %i89
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont1:                                            ; preds = %i89
  store i64 %res, ptr %r1, align 8
  br label %i90

cont6:                                            ; preds = %i92
  br label %i93

cont10:                                           ; preds = %i94
  br label %i95

cont15:                                           ; preds = %i97
  br label %i98

cont19:                                           ; preds = %i99
  br label %i100

cont24:                                           ; preds = %i101
  br label %i102

cont28:                                           ; preds = %i102
  br label %i103

cont31:                                           ; preds = %i104
  br label %i105

cont35:                                           ; preds = %i105
  br label %i106

cont39:                                           ; preds = %i106
  br label %i107

cont43:                                           ; preds = %i107
  br label %i108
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i45

i45:                                              ; preds = %i0
  br label %i60

i60:                                              ; preds = %i45
  br label %i84

i84:                                              ; preds = %i60
  br label %i109

i109:                                             ; preds = %i84
  store i64 0, ptr %r2, align 8
  br label %i110

i110:                                             ; preds = %i109
  store i64 0, ptr %r4, align 8
  br label %i111

i111:                                             ; preds = %i110
  store i64 2, ptr %r6, align 8
  br label %i112

i112:                                             ; preds = %i111
  store i64 3, ptr %r8, align 8
  br label %i113

i113:                                             ; preds = %i112
  store i64 0, ptr %r9, align 8
  br label %i114

i114:                                             ; preds = %i113
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons, ptr %r7, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i115:                                             ; preds = %cont
  %r6.v = load i64, ptr %r6, align 8
  %r7.v = load i64, ptr %r7, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r6.v, i64 %r7.v)
  store i64 %cons1, ptr %r5, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i116:                                             ; preds = %cont4
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons5, ptr %r3, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i117:                                             ; preds = %cont8
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons9, ptr %r1, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i118:                                             ; preds = %cont12
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %a0, align 8
  br label %i119

i119:                                             ; preds = %i118
  %guard13 = call i64 @rt_enter(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i120:                                             ; preds = %cont15
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r0, align 8
  br label %i121

i121:                                             ; preds = %i120
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r13, align 8
  br label %i122

i122:                                             ; preds = %i121
  %r0.v16 = load i64, ptr %r0, align 8
  store i64 %r0.v16, ptr %r16, align 8
  br label %i123

i123:                                             ; preds = %i122
  %r16.v = load i64, ptr %r16, align 8
  store i64 %r16.v, ptr %a0, align 8
  br label %i124

i124:                                             ; preds = %i123
  %guard17 = call i64 @rt_enter(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i125:                                             ; preds = %cont19
  %rr.v22 = load i64, ptr %rr, align 8
  store i64 %rr.v22, ptr %r15, align 8
  br label %i126

i126:                                             ; preds = %i125
  store i64 0, ptr %r17, align 8
  br label %i127

i127:                                             ; preds = %i126
  %r15.v = load i64, ptr %r15, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons23 = call i64 @rt_cons(ptr %0, i64 %r15.v, i64 %r17.v)
  store i64 %cons23, ptr %r14, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i128:                                             ; preds = %cont26
  %r13.v = load i64, ptr %r13, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cons27 = call i64 @rt_cons(ptr %0, i64 %r13.v, i64 %r14.v)
  store i64 %cons27, ptr %r11, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i129:                                             ; preds = %cont30
  store i64 0, ptr %r18, align 8
  br label %i130

i130:                                             ; preds = %i129
  store i64 0, ptr %r19, align 8
  br label %i131

i131:                                             ; preds = %i130
  %r18.v = load i64, ptr %r18, align 8
  %r19.v = load i64, ptr %r19, align 8
  %cons31 = call i64 @rt_cons(ptr %0, i64 %r18.v, i64 %r19.v)
  store i64 %cons31, ptr %r12, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i132:                                             ; preds = %cont34
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a0, align 8
  br label %i133

i133:                                             ; preds = %i132
  %r12.v = load i64, ptr %r12, align 8
  store i64 %r12.v, ptr %a1, align 8
  br label %i134

i134:                                             ; preds = %i133
  %guard35 = call i64 @rt_enter(ptr %0)
  %trip36 = icmp ne i64 %guard35, 0
  br i1 %trip36, label %exit, label %cont37

i135:                                             ; preds = %cont37
  %rr.v40 = load i64, ptr %rr, align 8
  store i64 %rr.v40, ptr %r10, align 8
  br label %i136

i136:                                             ; preds = %i135
  %r0.v41 = load i64, ptr %r0, align 8
  store i64 %r0.v41, ptr %r22, align 8
  br label %i137

i137:                                             ; preds = %i136
  store i64 2, ptr %r24, align 8
  br label %i138

i138:                                             ; preds = %i137
  store i64 3, ptr %r25, align 8
  br label %i139

i139:                                             ; preds = %i138
  store i64 2, ptr %r26, align 8
  br label %i140

i140:                                             ; preds = %i139
  store i64 0, ptr %r27, align 8
  br label %i141

i141:                                             ; preds = %i140
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %r28, align 8
  br label %i142

i142:                                             ; preds = %i141
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %r30, align 8
  br label %i143

i143:                                             ; preds = %i142
  %r24.v = load i64, ptr %r24, align 8
  store i64 %r24.v, ptr %r32, align 8
  br label %i144

i144:                                             ; preds = %i143
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r34, align 8
  br label %i145

i145:                                             ; preds = %i144
  store i64 0, ptr %r35, align 8
  br label %i146

i146:                                             ; preds = %i145
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons42 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons42, ptr %r33, align 8
  %guard43 = call i64 @rt_faulted(ptr %0)
  %trip44 = icmp ne i64 %guard43, 0
  br i1 %trip44, label %exit, label %cont45

i147:                                             ; preds = %cont45
  %r32.v = load i64, ptr %r32, align 8
  %r33.v = load i64, ptr %r33, align 8
  %cons46 = call i64 @rt_cons(ptr %0, i64 %r32.v, i64 %r33.v)
  store i64 %cons46, ptr %r31, align 8
  %guard47 = call i64 @rt_faulted(ptr %0)
  %trip48 = icmp ne i64 %guard47, 0
  br i1 %trip48, label %exit, label %cont49

i148:                                             ; preds = %cont49
  %r30.v = load i64, ptr %r30, align 8
  %r31.v = load i64, ptr %r31, align 8
  %cons50 = call i64 @rt_cons(ptr %0, i64 %r30.v, i64 %r31.v)
  store i64 %cons50, ptr %r29, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i149:                                             ; preds = %cont53
  %r28.v = load i64, ptr %r28, align 8
  %r29.v = load i64, ptr %r29, align 8
  %cons54 = call i64 @rt_cons(ptr %0, i64 %r28.v, i64 %r29.v)
  store i64 %cons54, ptr %r23, align 8
  %guard55 = call i64 @rt_faulted(ptr %0)
  %trip56 = icmp ne i64 %guard55, 0
  br i1 %trip56, label %exit, label %cont57

i150:                                             ; preds = %cont57
  %r22.v = load i64, ptr %r22, align 8
  store i64 %r22.v, ptr %a0, align 8
  br label %i151

i151:                                             ; preds = %i150
  %r23.v = load i64, ptr %r23, align 8
  store i64 %r23.v, ptr %a1, align 8
  br label %i152

i152:                                             ; preds = %i151
  %guard58 = call i64 @rt_enter(ptr %0)
  %trip59 = icmp ne i64 %guard58, 0
  br i1 %trip59, label %exit, label %cont60

i153:                                             ; preds = %cont60
  %rr.v64 = load i64, ptr %rr, align 8
  store i64 %rr.v64, ptr %r21, align 8
  br label %i154

i154:                                             ; preds = %i153
  store i64 0, ptr %r36, align 8
  br label %i155

i155:                                             ; preds = %i154
  %r21.v = load i64, ptr %r21, align 8
  %r36.v = load i64, ptr %r36, align 8
  %cons65 = call i64 @rt_cons(ptr %0, i64 %r21.v, i64 %r36.v)
  store i64 %cons65, ptr %r20, align 8
  %guard66 = call i64 @rt_faulted(ptr %0)
  %trip67 = icmp ne i64 %guard66, 0
  br i1 %trip67, label %exit, label %cont68

i156:                                             ; preds = %cont68
  %r10.v = load i64, ptr %r10, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cons69 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r20.v)
  store i64 %cons69, ptr %rr, align 8
  %guard70 = call i64 @rt_faulted(ptr %0)
  %trip71 = icmp ne i64 %guard70, 0
  br i1 %trip71, label %exit, label %cont72

i157:                                             ; preds = %cont72
  %rr.v73 = load i64, ptr %rr, align 8
  ret i64 %rr.v73

exit:                                             ; preds = %i156, %i155, %i152, %i149, %i148, %i147, %i146, %i134, %i131, %i128, %i127, %i124, %i119, %i117, %i116, %i115, %i114
  ret i64 0

cont:                                             ; preds = %i114
  br label %i115

cont4:                                            ; preds = %i115
  br label %i116

cont8:                                            ; preds = %i116
  br label %i117

cont12:                                           ; preds = %i117
  br label %i118

cont15:                                           ; preds = %i119
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @move_right.16(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i120

cont19:                                           ; preds = %i124
  %a0.v20 = load i64, ptr %a0, align 8
  %call21 = call i64 @move_right.16(ptr %0, i64 %a0.v20)
  store i64 %call21, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i125

cont26:                                           ; preds = %i127
  br label %i128

cont30:                                           ; preds = %i128
  br label %i129

cont34:                                           ; preds = %i131
  br label %i132

cont37:                                           ; preds = %i134
  %a0.v38 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call39 = call i64 @"$list_map.12"(ptr %0, i64 %a0.v38, i64 %a1.v)
  store i64 %call39, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i135

cont45:                                           ; preds = %i146
  br label %i147

cont49:                                           ; preds = %i147
  br label %i148

cont53:                                           ; preds = %i148
  br label %i149

cont57:                                           ; preds = %i149
  br label %i150

cont60:                                           ; preds = %i152
  %a0.v61 = load i64, ptr %a0, align 8
  %a1.v62 = load i64, ptr %a1, align 8
  %call63 = call i64 @"$eq0.0"(ptr %0, i64 %a0.v61, i64 %a1.v62)
  store i64 %call63, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i153

cont68:                                           ; preds = %i155
  br label %i156

cont72:                                           ; preds = %i156
  br label %i157
}

; Function Attrs: minsize optsize
define private i64 @"$eq0.0"(ptr %0, i64 %1, i64 %2) #1 {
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
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i6

i6:                                               ; preds = %i5
  %r6.v = load i64, ptr %r6, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r6.v)
  store i64 %head1, ptr %r5, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i7:                                               ; preds = %cont4
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i8

i8:                                               ; preds = %i7
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i43, label %i9

i9:                                               ; preds = %i8
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r8, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r8.v = load i64, ptr %r8, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r8.v)
  store i64 %tail, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i11:                                              ; preds = %cont8
  %r1.v9 = load i64, ptr %r1, align 8
  store i64 %r1.v9, ptr %r10, align 8
  br label %i12

i12:                                              ; preds = %i11
  %r10.v = load i64, ptr %r10, align 8
  %tail10 = call i64 @rt_tail(ptr %0, i64 %r10.v)
  store i64 %tail10, ptr %r9, align 8
  %guard11 = call i64 @rt_faulted(ptr %0)
  %trip12 = icmp ne i64 %guard11, 0
  br i1 %trip12, label %exit, label %cont13

i13:                                              ; preds = %cont13
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r13, align 8
  br label %i14

i14:                                              ; preds = %i13
  %r13.v = load i64, ptr %r13, align 8
  %head14 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head14, ptr %r12, align 8
  %guard15 = call i64 @rt_faulted(ptr %0)
  %trip16 = icmp ne i64 %guard15, 0
  br i1 %trip16, label %exit, label %cont17

i15:                                              ; preds = %cont17
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %r15, align 8
  br label %i16

i16:                                              ; preds = %i15
  %r15.v = load i64, ptr %r15, align 8
  %head18 = call i64 @rt_head(ptr %0, i64 %r15.v)
  store i64 %head18, ptr %r14, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i17:                                              ; preds = %cont21
  %r12.v = load i64, ptr %r12, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cmp22 = icmp eq i64 %r12.v, %r14.v
  %cmpw23 = zext i1 %cmp22 to i64
  store i64 %cmpw23, ptr %r11, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r11.v = load i64, ptr %r11, align 8
  %jz24 = icmp eq i64 %r11.v, 0
  br i1 %jz24, label %i41, label %i19

i19:                                              ; preds = %i18
  %r7.v25 = load i64, ptr %r7, align 8
  store i64 %r7.v25, ptr %r17, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r17.v = load i64, ptr %r17, align 8
  %tail26 = call i64 @rt_tail(ptr %0, i64 %r17.v)
  store i64 %tail26, ptr %r16, align 8
  %guard27 = call i64 @rt_faulted(ptr %0)
  %trip28 = icmp ne i64 %guard27, 0
  br i1 %trip28, label %exit, label %cont29

i21:                                              ; preds = %cont29
  %r9.v30 = load i64, ptr %r9, align 8
  store i64 %r9.v30, ptr %r19, align 8
  br label %i22

i22:                                              ; preds = %i21
  %r19.v = load i64, ptr %r19, align 8
  %tail31 = call i64 @rt_tail(ptr %0, i64 %r19.v)
  store i64 %tail31, ptr %r18, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i23:                                              ; preds = %cont34
  %r16.v = load i64, ptr %r16, align 8
  store i64 %r16.v, ptr %r22, align 8
  br label %i24

i24:                                              ; preds = %i23
  %r22.v = load i64, ptr %r22, align 8
  %head35 = call i64 @rt_head(ptr %0, i64 %r22.v)
  store i64 %head35, ptr %r21, align 8
  %guard36 = call i64 @rt_faulted(ptr %0)
  %trip37 = icmp ne i64 %guard36, 0
  br i1 %trip37, label %exit, label %cont38

i25:                                              ; preds = %cont38
  %r18.v = load i64, ptr %r18, align 8
  store i64 %r18.v, ptr %r24, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r24.v = load i64, ptr %r24, align 8
  %head39 = call i64 @rt_head(ptr %0, i64 %r24.v)
  store i64 %head39, ptr %r23, align 8
  %guard40 = call i64 @rt_faulted(ptr %0)
  %trip41 = icmp ne i64 %guard40, 0
  br i1 %trip41, label %exit, label %cont42

i27:                                              ; preds = %cont42
  %r21.v = load i64, ptr %r21, align 8
  %r23.v = load i64, ptr %r23, align 8
  %cmp43 = icmp eq i64 %r21.v, %r23.v
  %cmpw44 = zext i1 %cmp43 to i64
  store i64 %cmpw44, ptr %r20, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r20.v = load i64, ptr %r20, align 8
  %jz45 = icmp eq i64 %r20.v, 0
  br i1 %jz45, label %i39, label %i29

i29:                                              ; preds = %i28
  %r16.v46 = load i64, ptr %r16, align 8
  store i64 %r16.v46, ptr %r26, align 8
  br label %i30

i30:                                              ; preds = %i29
  %r26.v = load i64, ptr %r26, align 8
  %tail47 = call i64 @rt_tail(ptr %0, i64 %r26.v)
  store i64 %tail47, ptr %r25, align 8
  %guard48 = call i64 @rt_faulted(ptr %0)
  %trip49 = icmp ne i64 %guard48, 0
  br i1 %trip49, label %exit, label %cont50

i31:                                              ; preds = %cont50
  %r18.v51 = load i64, ptr %r18, align 8
  store i64 %r18.v51, ptr %r28, align 8
  br label %i32

i32:                                              ; preds = %i31
  %r28.v = load i64, ptr %r28, align 8
  %tail52 = call i64 @rt_tail(ptr %0, i64 %r28.v)
  store i64 %tail52, ptr %r27, align 8
  %guard53 = call i64 @rt_faulted(ptr %0)
  %trip54 = icmp ne i64 %guard53, 0
  br i1 %trip54, label %exit, label %cont55

i33:                                              ; preds = %cont55
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r30, align 8
  br label %i34

i34:                                              ; preds = %i33
  %r30.v = load i64, ptr %r30, align 8
  %head56 = call i64 @rt_head(ptr %0, i64 %r30.v)
  store i64 %head56, ptr %r29, align 8
  %guard57 = call i64 @rt_faulted(ptr %0)
  %trip58 = icmp ne i64 %guard57, 0
  br i1 %trip58, label %exit, label %cont59

i35:                                              ; preds = %cont59
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %r32, align 8
  br label %i36

i36:                                              ; preds = %i35
  %r32.v = load i64, ptr %r32, align 8
  %head60 = call i64 @rt_head(ptr %0, i64 %r32.v)
  store i64 %head60, ptr %r31, align 8
  %guard61 = call i64 @rt_faulted(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i37:                                              ; preds = %cont63
  %r29.v = load i64, ptr %r29, align 8
  %r31.v = load i64, ptr %r31, align 8
  %cmp64 = icmp eq i64 %r29.v, %r31.v
  %cmpw65 = zext i1 %cmp64 to i64
  store i64 %cmpw65, ptr %rr, align 8
  br label %i38

i38:                                              ; preds = %i37
  br label %i40

i39:                                              ; preds = %i28
  store i64 0, ptr %rr, align 8
  br label %i40

i40:                                              ; preds = %i39, %i38
  br label %i42

i41:                                              ; preds = %i18
  store i64 0, ptr %rr, align 8
  br label %i42

i42:                                              ; preds = %i41, %i40
  br label %i44

i43:                                              ; preds = %i8
  store i64 0, ptr %rr, align 8
  br label %i44

i44:                                              ; preds = %i43, %i42
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i36, %i34, %i32, %i30, %i26, %i24, %i22, %i20, %i16, %i14, %i12, %i10, %i6, %i4
  ret i64 0

cont:                                             ; preds = %i4
  br label %i5

cont4:                                            ; preds = %i6
  br label %i7

cont8:                                            ; preds = %i10
  br label %i11

cont13:                                           ; preds = %i12
  br label %i13

cont17:                                           ; preds = %i14
  br label %i15

cont21:                                           ; preds = %i16
  br label %i17

cont29:                                           ; preds = %i20
  br label %i21

cont34:                                           ; preds = %i22
  br label %i23

cont38:                                           ; preds = %i24
  br label %i25

cont42:                                           ; preds = %i26
  br label %i27

cont50:                                           ; preds = %i30
  br label %i31

cont55:                                           ; preds = %i32
  br label %i33

cont59:                                           ; preds = %i34
  br label %i35

cont63:                                           ; preds = %i36
  br label %i37
}

; Function Attrs: minsize optsize
define private i64 @"$apply1.8"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i46

i46:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i47

i47:                                              ; preds = %i46
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i48

i48:                                              ; preds = %i47
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i49

i49:                                              ; preds = %i48
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i50:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i51

i51:                                              ; preds = %i50
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i52

i52:                                              ; preds = %i51
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i57, label %i53

i53:                                              ; preds = %i52
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r7, align 8
  br label %i55

i55:                                              ; preds = %i54
  %r7.v = load i64, ptr %r7, align 8
  %head1 = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head1, ptr %rr, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i56:                                              ; preds = %cont4
  br label %i59

i57:                                              ; preds = %i52
  store i64 0, ptr %r8, align 8
  br label %i58

i58:                                              ; preds = %i57
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %rr, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i59:                                              ; preds = %cont8, %i56
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i58, %i55, %i49
  ret i64 0

cont:                                             ; preds = %i49
  br label %i50

cont4:                                            ; preds = %i55
  br label %i56

cont8:                                            ; preds = %i58
  br label %i59
}

; Function Attrs: minsize optsize
define private i64 @"$list_map.12"(ptr %0, i64 %1, i64 %2) #1 {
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
  br label %i61

i61:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i62

i62:                                              ; preds = %i61
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r3.v = load i64, ptr %r3, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r3.v)
  store i64 %isempty, ptr %r2, align 8
  br label %i65

i65:                                              ; preds = %i64
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i68, label %i66

i66:                                              ; preds = %i65
  store i64 0, ptr %rr, align 8
  br label %i67

i67:                                              ; preds = %i66
  br label %i83

i68:                                              ; preds = %i65
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r5, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r7, align 8
  br label %i70

i70:                                              ; preds = %i69
  %r7.v = load i64, ptr %r7, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r7.v)
  store i64 %head, ptr %r6, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i71:                                              ; preds = %cont
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %a0, align 8
  br label %i72

i72:                                              ; preds = %i71
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a1, align 8
  br label %i73

i73:                                              ; preds = %i72
  %guard2 = call i64 @rt_enter(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i74:                                              ; preds = %cont4
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r4, align 8
  br label %i75

i75:                                              ; preds = %i74
  %r0.v7 = load i64, ptr %r0, align 8
  store i64 %r0.v7, ptr %r11, align 8
  br label %i76

i76:                                              ; preds = %i75
  %r11.v = load i64, ptr %r11, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r11.v)
  store i64 %tail, ptr %r9, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i77:                                              ; preds = %cont10
  %r1.v11 = load i64, ptr %r1, align 8
  store i64 %r1.v11, ptr %r10, align 8
  br label %i78

i78:                                              ; preds = %i77
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i79

i79:                                              ; preds = %i78
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard12 = call i64 @rt_enter(ptr %0)
  %trip13 = icmp ne i64 %guard12, 0
  br i1 %trip13, label %exit, label %cont14

i81:                                              ; preds = %cont14
  %rr.v18 = load i64, ptr %rr, align 8
  store i64 %rr.v18, ptr %r8, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r4.v = load i64, ptr %r4, align 8
  %r8.v = load i64, ptr %r8, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r8.v)
  store i64 %cons, ptr %rr, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i83:                                              ; preds = %cont21, %i67
  %rr.v22 = load i64, ptr %rr, align 8
  ret i64 %rr.v22

exit:                                             ; preds = %i82, %i80, %i76, %i73, %i70
  ret i64 0

cont:                                             ; preds = %i70
  br label %i71

cont4:                                            ; preds = %i73
  %a0.v5 = load i64, ptr %a0, align 8
  %a1.v6 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.8"(ptr %0, i64 %a0.v5, i64 %a1.v6)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i74

cont10:                                           ; preds = %i76
  br label %i77

cont14:                                           ; preds = %i80
  %a0.v15 = load i64, ptr %a0, align 8
  %a1.v16 = load i64, ptr %a1, align 8
  %call17 = call i64 @"$list_map.12"(ptr %0, i64 %a0.v15, i64 %a1.v16)
  store i64 %call17, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i81

cont21:                                           ; preds = %i82
  br label %i83
}

; Function Attrs: minsize optsize
define private i64 @move_right.16(ptr %0, i64 %1) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i85

i85:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i86

i86:                                              ; preds = %i85
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r3, align 8
  br label %i87

i87:                                              ; preds = %i86
  %r3.v = load i64, ptr %r3, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r3.v)
  store i64 %head, ptr %r2, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i88:                                              ; preds = %cont
  store i64 2, ptr %r4, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r2.v = load i64, ptr %r2, align 8
  %r4.v = load i64, ptr %r4, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r2.v, i64 %r4.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont1

i90:                                              ; preds = %cont1
  %r0.v3 = load i64, ptr %r0, align 8
  store i64 %r0.v3, ptr %r5, align 8
  br label %i91

i91:                                              ; preds = %i90
  %r5.v = load i64, ptr %r5, align 8
  store i64 %r5.v, ptr %r7, align 8
  br label %i92

i92:                                              ; preds = %i91
  %r7.v = load i64, ptr %r7, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r7.v)
  store i64 %tail, ptr %r6, align 8
  %guard4 = call i64 @rt_faulted(ptr %0)
  %trip5 = icmp ne i64 %guard4, 0
  br i1 %trip5, label %exit, label %cont6

i93:                                              ; preds = %cont6
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %r9, align 8
  br label %i94

i94:                                              ; preds = %i93
  %r9.v = load i64, ptr %r9, align 8
  %tail7 = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail7, ptr %r8, align 8
  %guard8 = call i64 @rt_faulted(ptr %0)
  %trip9 = icmp ne i64 %guard8, 0
  br i1 %trip9, label %exit, label %cont10

i95:                                              ; preds = %cont10
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r10, align 8
  br label %i96

i96:                                              ; preds = %i95
  %r6.v11 = load i64, ptr %r6, align 8
  store i64 %r6.v11, ptr %r13, align 8
  br label %i97

i97:                                              ; preds = %i96
  %r13.v = load i64, ptr %r13, align 8
  %head12 = call i64 @rt_head(ptr %0, i64 %r13.v)
  store i64 %head12, ptr %r12, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i98:                                              ; preds = %cont15
  %r8.v = load i64, ptr %r8, align 8
  store i64 %r8.v, ptr %r16, align 8
  br label %i99

i99:                                              ; preds = %i98
  %r16.v = load i64, ptr %r16, align 8
  %head16 = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head16, ptr %r15, align 8
  %guard17 = call i64 @rt_faulted(ptr %0)
  %trip18 = icmp ne i64 %guard17, 0
  br i1 %trip18, label %exit, label %cont19

i100:                                             ; preds = %cont19
  %r8.v20 = load i64, ptr %r8, align 8
  store i64 %r8.v20, ptr %r20, align 8
  br label %i101

i101:                                             ; preds = %i100
  %r20.v = load i64, ptr %r20, align 8
  %tail21 = call i64 @rt_tail(ptr %0, i64 %r20.v)
  store i64 %tail21, ptr %r19, align 8
  %guard22 = call i64 @rt_faulted(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i102:                                             ; preds = %cont24
  %r19.v = load i64, ptr %r19, align 8
  %head25 = call i64 @rt_head(ptr %0, i64 %r19.v)
  store i64 %head25, ptr %r18, align 8
  %guard26 = call i64 @rt_faulted(ptr %0)
  %trip27 = icmp ne i64 %guard26, 0
  br i1 %trip27, label %exit, label %cont28

i103:                                             ; preds = %cont28
  store i64 0, ptr %r21, align 8
  br label %i104

i104:                                             ; preds = %i103
  %r18.v = load i64, ptr %r18, align 8
  %r21.v = load i64, ptr %r21, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r18.v, i64 %r21.v)
  store i64 %cons, ptr %r17, align 8
  %guard29 = call i64 @rt_faulted(ptr %0)
  %trip30 = icmp ne i64 %guard29, 0
  br i1 %trip30, label %exit, label %cont31

i105:                                             ; preds = %cont31
  %r15.v = load i64, ptr %r15, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons32 = call i64 @rt_cons(ptr %0, i64 %r15.v, i64 %r17.v)
  store i64 %cons32, ptr %r14, align 8
  %guard33 = call i64 @rt_faulted(ptr %0)
  %trip34 = icmp ne i64 %guard33, 0
  br i1 %trip34, label %exit, label %cont35

i106:                                             ; preds = %cont35
  %r12.v = load i64, ptr %r12, align 8
  %r14.v = load i64, ptr %r14, align 8
  %cons36 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r14.v)
  store i64 %cons36, ptr %r11, align 8
  %guard37 = call i64 @rt_faulted(ptr %0)
  %trip38 = icmp ne i64 %guard37, 0
  br i1 %trip38, label %exit, label %cont39

i107:                                             ; preds = %cont39
  %r10.v = load i64, ptr %r10, align 8
  %r11.v = load i64, ptr %r11, align 8
  %cons40 = call i64 @rt_cons(ptr %0, i64 %r10.v, i64 %r11.v)
  store i64 %cons40, ptr %rr, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i108:                                             ; preds = %cont43
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i107, %i106, %i105, %i104, %i102, %i101, %i99, %i97, %i94, %i92, %trap, %i87
  ret i64 0

cont:                                             ; preds = %i87
  br label %i88

trap:                                             ; preds = %i89
  %trap2 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont1:                                            ; preds = %i89
  store i64 %res, ptr %r1, align 8
  br label %i90

cont6:                                            ; preds = %i92
  br label %i93

cont10:                                           ; preds = %i94
  br label %i95

cont15:                                           ; preds = %i97
  br label %i98

cont19:                                           ; preds = %i99
  br label %i100

cont24:                                           ; preds = %i101
  br label %i102

cont28:                                           ; preds = %i102
  br label %i103

cont31:                                           ; preds = %i104
  br label %i105

cont35:                                           ; preds = %i105
  br label %i106

cont39:                                           ; preds = %i106
  br label %i107

cont43:                                           ; preds = %i107
  br label %i108
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
