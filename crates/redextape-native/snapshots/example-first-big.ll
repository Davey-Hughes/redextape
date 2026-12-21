;; example-first-big
;; source:
;;   fn big(x) {
;;       x > 10
;;   }
;;
;;   let first = match [12, 4] {
;;       [] => Option::None,
;;       [x] => if big(x) {
;;           Option::Some(x)
;;       } else {
;;           Option::None
;;       }
;;       all => all.find(big),
;;   };
;;
;;   first.and_then(|x| Option::Some(x + 3)).unwrap_or(0)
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i16

i16:                                              ; preds = %i0
  br label %i22

i22:                                              ; preds = %i16
  br label %i51

i51:                                              ; preds = %i22
  br label %i86

i86:                                              ; preds = %i51
  br label %i102

i102:                                             ; preds = %i86
  br label %i124

i124:                                             ; preds = %i102
  store i64 12, ptr %r2, align 8
  br label %i125

i125:                                             ; preds = %i124
  store i64 4, ptr %r4, align 8
  br label %i126

i126:                                             ; preds = %i125
  store i64 0, ptr %r5, align 8
  br label %i127

i127:                                             ; preds = %i126
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i128:                                             ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i129:                                             ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r7, align 8
  br label %i130

i130:                                             ; preds = %i129
  %r7.v = load i64, ptr %r7, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r7.v)
  store i64 %isempty, ptr %r6, align 8
  br label %i131

i131:                                             ; preds = %i130
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i136, label %i132

i132:                                             ; preds = %i131
  store i64 0, ptr %r8, align 8
  br label %i133

i133:                                             ; preds = %i132
  store i64 0, ptr %r9, align 8
  br label %i134

i134:                                             ; preds = %i133
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons5, ptr %r0, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i135:                                             ; preds = %cont8
  br label %i171

i136:                                             ; preds = %i131
  %r1.v9 = load i64, ptr %r1, align 8
  store i64 %r1.v9, ptr %r12, align 8
  br label %i137

i137:                                             ; preds = %i136
  %r12.v = load i64, ptr %r12, align 8
  %isempty10 = call i64 @rt_is_empty(ptr %0, i64 %r12.v)
  store i64 %isempty10, ptr %r11, align 8
  br label %i138

i138:                                             ; preds = %i137
  %r11.v = load i64, ptr %r11, align 8
  %jz11 = icmp eq i64 %r11.v, 0
  br i1 %jz11, label %i141, label %i139

i139:                                             ; preds = %i138
  store i64 0, ptr %r10, align 8
  br label %i140

i140:                                             ; preds = %i139
  br label %i144

i141:                                             ; preds = %i138
  %r1.v12 = load i64, ptr %r1, align 8
  store i64 %r1.v12, ptr %r14, align 8
  br label %i142

i142:                                             ; preds = %i141
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r13, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i143:                                             ; preds = %cont15
  %r13.v = load i64, ptr %r13, align 8
  %isempty16 = call i64 @rt_is_empty(ptr %0, i64 %r13.v)
  store i64 %isempty16, ptr %r10, align 8
  br label %i144

i144:                                             ; preds = %i143, %i140
  %r10.v = load i64, ptr %r10, align 8
  %jz17 = icmp eq i64 %r10.v, 0
  br i1 %jz17, label %i162, label %i145

i145:                                             ; preds = %i144
  %r1.v18 = load i64, ptr %r1, align 8
  store i64 %r1.v18, ptr %r16, align 8
  br label %i146

i146:                                             ; preds = %i145
  %r16.v = load i64, ptr %r16, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head, ptr %r15, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i147:                                             ; preds = %cont21
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %r18, align 8
  br label %i148

i148:                                             ; preds = %i147
  %r18.v = load i64, ptr %r18, align 8
  store i64 %r18.v, ptr %a0, align 8
  br label %i149

i149:                                             ; preds = %i148
  %guard22 = call i64 @rt_enter(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i150:                                             ; preds = %cont24
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r17, align 8
  br label %i151

i151:                                             ; preds = %i150
  %r17.v = load i64, ptr %r17, align 8
  %jz25 = icmp eq i64 %r17.v, 0
  br i1 %jz25, label %i158, label %i152

i152:                                             ; preds = %i151
  store i64 1, ptr %r19, align 8
  br label %i153

i153:                                             ; preds = %i152
  %r15.v26 = load i64, ptr %r15, align 8
  store i64 %r15.v26, ptr %r21, align 8
  br label %i154

i154:                                             ; preds = %i153
  store i64 0, ptr %r22, align 8
  br label %i155

i155:                                             ; preds = %i154
  %r21.v = load i64, ptr %r21, align 8
  %r22.v = load i64, ptr %r22, align 8
  %cons27 = call i64 @rt_cons(ptr %0, i64 %r21.v, i64 %r22.v)
  store i64 %cons27, ptr %r20, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i156:                                             ; preds = %cont30
  %r19.v = load i64, ptr %r19, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cons31 = call i64 @rt_cons(ptr %0, i64 %r19.v, i64 %r20.v)
  store i64 %cons31, ptr %r0, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i157:                                             ; preds = %cont34
  br label %i161

i158:                                             ; preds = %i151
  store i64 0, ptr %r23, align 8
  br label %i159

i159:                                             ; preds = %i158
  store i64 0, ptr %r24, align 8
  br label %i160

i160:                                             ; preds = %i159
  %r23.v = load i64, ptr %r23, align 8
  %r24.v = load i64, ptr %r24, align 8
  %cons35 = call i64 @rt_cons(ptr %0, i64 %r23.v, i64 %r24.v)
  store i64 %cons35, ptr %r0, align 8
  %guard36 = call i64 @rt_faulted(ptr %0)
  %trip37 = icmp ne i64 %guard36, 0
  br i1 %trip37, label %exit, label %cont38

i161:                                             ; preds = %cont38, %i157
  br label %i171

i162:                                             ; preds = %i144
  %r1.v39 = load i64, ptr %r1, align 8
  store i64 %r1.v39, ptr %r25, align 8
  br label %i163

i163:                                             ; preds = %i162
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r26, align 8
  br label %i164

i164:                                             ; preds = %i163
  store i64 0, ptr %r28, align 8
  br label %i165

i165:                                             ; preds = %i164
  store i64 0, ptr %r29, align 8
  br label %i166

i166:                                             ; preds = %i165
  %r28.v = load i64, ptr %r28, align 8
  %r29.v = load i64, ptr %r29, align 8
  %cons40 = call i64 @rt_cons(ptr %0, i64 %r28.v, i64 %r29.v)
  store i64 %cons40, ptr %r27, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i167:                                             ; preds = %cont43
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %a0, align 8
  br label %i168

i168:                                             ; preds = %i167
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %a1, align 8
  br label %i169

i169:                                             ; preds = %i168
  %guard44 = call i64 @rt_enter(ptr %0)
  %trip45 = icmp ne i64 %guard44, 0
  br i1 %trip45, label %exit, label %cont46

i170:                                             ; preds = %cont46
  %rr.v49 = load i64, ptr %rr, align 8
  store i64 %rr.v49, ptr %r0, align 8
  br label %i171

i171:                                             ; preds = %i170, %i161, %i135
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r32, align 8
  br label %i172

i172:                                             ; preds = %i171
  store i64 1, ptr %r34, align 8
  br label %i173

i173:                                             ; preds = %i172
  store i64 0, ptr %r35, align 8
  br label %i174

i174:                                             ; preds = %i173
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons50 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons50, ptr %r33, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i175:                                             ; preds = %cont53
  %r32.v = load i64, ptr %r32, align 8
  store i64 %r32.v, ptr %a0, align 8
  br label %i176

i176:                                             ; preds = %i175
  %r33.v = load i64, ptr %r33, align 8
  store i64 %r33.v, ptr %a1, align 8
  br label %i177

i177:                                             ; preds = %i176
  %guard54 = call i64 @rt_enter(ptr %0)
  %trip55 = icmp ne i64 %guard54, 0
  br i1 %trip55, label %exit, label %cont56

i178:                                             ; preds = %cont56
  %rr.v60 = load i64, ptr %rr, align 8
  store i64 %rr.v60, ptr %r30, align 8
  br label %i179

i179:                                             ; preds = %i178
  store i64 0, ptr %r31, align 8
  br label %i180

i180:                                             ; preds = %i179
  %r30.v = load i64, ptr %r30, align 8
  store i64 %r30.v, ptr %a0, align 8
  br label %i181

i181:                                             ; preds = %i180
  %r31.v = load i64, ptr %r31, align 8
  store i64 %r31.v, ptr %a1, align 8
  br label %i182

i182:                                             ; preds = %i181
  %guard61 = call i64 @rt_enter(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i183:                                             ; preds = %cont63
  %rr.v67 = load i64, ptr %rr, align 8
  ret i64 %rr.v67

exit:                                             ; preds = %i182, %i177, %i174, %i169, %i166, %i160, %i156, %i155, %i149, %i146, %i142, %i134, %i128, %i127
  ret i64 0

cont:                                             ; preds = %i127
  br label %i128

cont4:                                            ; preds = %i128
  br label %i129

cont8:                                            ; preds = %i134
  br label %i135

cont15:                                           ; preds = %i142
  br label %i143

cont21:                                           ; preds = %i146
  br label %i147

cont24:                                           ; preds = %i149
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @big.4(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i150

cont30:                                           ; preds = %i155
  br label %i156

cont34:                                           ; preds = %i156
  br label %i157

cont38:                                           ; preds = %i160
  br label %i161

cont43:                                           ; preds = %i166
  br label %i167

cont46:                                           ; preds = %i169
  %a0.v47 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call48 = call i64 @"$list_find.12"(ptr %0, i64 %a0.v47, i64 %a1.v)
  store i64 %call48, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i170

cont53:                                           ; preds = %i174
  br label %i175

cont56:                                           ; preds = %i177
  %a0.v57 = load i64, ptr %a0, align 8
  %a1.v58 = load i64, ptr %a1, align 8
  %call59 = call i64 @"$option_and_then.26"(ptr %0, i64 %a0.v57, i64 %a1.v58)
  store i64 %call59, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i178

cont63:                                           ; preds = %i182
  %a0.v64 = load i64, ptr %a0, align 8
  %a1.v65 = load i64, ptr %a1, align 8
  %call66 = call i64 @"$option_unwrap_or.22"(ptr %0, i64 %a0.v64, i64 %a1.v65)
  store i64 %call66, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i183
}

define private i64 @"$list_first.0"(ptr %0, i64 %1) {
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
  br i1 %jz, label %i9, label %i5

i5:                                               ; preds = %i4
  store i64 0, ptr %r3, align 8
  br label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %r4, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r4.v)
  store i64 %cons, ptr %rr, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i8:                                               ; preds = %cont
  br label %i15

i9:                                               ; preds = %i4
  store i64 1, ptr %r5, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r8, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r8.v = load i64, ptr %r8, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head, ptr %r7, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  store i64 0, ptr %r9, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r7.v = load i64, ptr %r7, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r9.v)
  store i64 %cons5, ptr %r6, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i14:                                              ; preds = %cont8
  %r5.v = load i64, ptr %r5, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r6.v)
  store i64 %cons9, ptr %rr, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i15:                                              ; preds = %cont12, %i8
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i14, %i13, %i11, %i7
  ret i64 0

cont:                                             ; preds = %i7
  br label %i8

cont4:                                            ; preds = %i11
  br label %i12

cont8:                                            ; preds = %i13
  br label %i14

cont12:                                           ; preds = %i14
  br label %i15
}

define private i64 @big.4(ptr %0, i64 %1) {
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
  br label %i17

i17:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r1, align 8
  br label %i19

i19:                                              ; preds = %i18
  store i64 10, ptr %r2, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cmp = icmp sgt i64 %r1.v, %r2.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %rr, align 8
  br label %i21

i21:                                              ; preds = %i20
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; No predecessors!
  ret i64 0
}

define private i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i23

i23:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i24

i24:                                              ; preds = %i23
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i27:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i34, label %i30

i30:                                              ; preds = %i29
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i33:                                              ; preds = %cont3
  br label %i50

i34:                                              ; preds = %i29
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r9, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r9.v = load i64, ptr %r9, align 8
  %head6 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head6, ptr %r8, align 8
  %guard7 = call i64 @rt_faulted(ptr %0)
  %trip8 = icmp ne i64 %guard7, 0
  br i1 %trip8, label %exit, label %cont9

i36:                                              ; preds = %cont9
  store i64 1, ptr %r10, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r8.v = load i64, ptr %r8, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cmp10 = icmp eq i64 %r8.v, %r10.v
  %cmpw11 = zext i1 %cmp10 to i64
  store i64 %cmpw11, ptr %r7, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r7.v = load i64, ptr %r7, align 8
  %jz12 = icmp eq i64 %r7.v, 0
  br i1 %jz12, label %i48, label %i39

i39:                                              ; preds = %i38
  %r1.v13 = load i64, ptr %r1, align 8
  store i64 %r1.v13, ptr %r11, align 8
  br label %i40

i40:                                              ; preds = %i39
  store i64 1, ptr %r12, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %r15, align 8
  br label %i42

i42:                                              ; preds = %i41
  store i64 3, ptr %r16, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r15.v, i64 %r16.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i44:                                              ; preds = %cont14
  store i64 0, ptr %r17, align 8
  br label %i45

i45:                                              ; preds = %i44
  %r14.v = load i64, ptr %r14, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r17.v)
  store i64 %cons, ptr %r13, align 8
  %guard16 = call i64 @rt_faulted(ptr %0)
  %trip17 = icmp ne i64 %guard16, 0
  br i1 %trip17, label %exit, label %cont18

i46:                                              ; preds = %cont18
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons19 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons19, ptr %rr, align 8
  %guard20 = call i64 @rt_faulted(ptr %0)
  %trip21 = icmp ne i64 %guard20, 0
  br i1 %trip21, label %exit, label %cont22

i47:                                              ; preds = %cont22
  br label %i50

i48:                                              ; preds = %i38
  store i64 0, ptr %r18, align 8
  br label %i49

i49:                                              ; preds = %i48
  %r18.v = load i64, ptr %r18, align 8
  %head23 = call i64 @rt_head(ptr %0, i64 %r18.v)
  store i64 %head23, ptr %rr, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i50:                                              ; preds = %cont26, %i47, %i33
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i49, %i46, %i45, %trap, %i35, %i32, %i26
  ret i64 0

cont:                                             ; preds = %i26
  br label %i27

cont3:                                            ; preds = %i32
  %a0.v4 = load i64, ptr %a0, align 8
  %call = call i64 @big.4(ptr %0, i64 %a0.v4)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i33

cont9:                                            ; preds = %i35
  br label %i36

trap:                                             ; preds = %i43
  %trap15 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont14:                                           ; preds = %i43
  store i64 %res, ptr %r14, align 8
  br label %i44

cont18:                                           ; preds = %i45
  br label %i46

cont22:                                           ; preds = %i46
  br label %i47

cont26:                                           ; preds = %i49
  br label %i50
}

define private i64 @"$list_find.12"(ptr %0, i64 %1, i64 %2) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i52

i52:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i53

i53:                                              ; preds = %i52
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i55

i55:                                              ; preds = %cont16, %i54
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r7, align 8
  br label %i56

i56:                                              ; preds = %i55
  %r7.v = load i64, ptr %r7, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r7.v)
  store i64 %isempty, ptr %r6, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i60, label %i58

i58:                                              ; preds = %i57
  store i64 0, ptr %r5, align 8
  br label %i59

i59:                                              ; preds = %i58
  br label %i61

i60:                                              ; preds = %i57
  store i64 1, ptr %r5, align 8
  br label %i61

i61:                                              ; preds = %i60, %i59
  %r5.v = load i64, ptr %r5, align 8
  %jz1 = icmp eq i64 %r5.v, 0
  br i1 %jz1, label %i74, label %i62

i62:                                              ; preds = %i61
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r9, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r2.v2 = load i64, ptr %r2, align 8
  store i64 %r2.v2, ptr %r11, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r11.v = load i64, ptr %r11, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r11.v)
  store i64 %head, ptr %r10, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i65:                                              ; preds = %cont
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i66

i66:                                              ; preds = %i65
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i67

i67:                                              ; preds = %i66
  %guard3 = call i64 @rt_enter(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i68:                                              ; preds = %cont5
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r8, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r8.v = load i64, ptr %r8, align 8
  %jz8 = icmp eq i64 %r8.v, 0
  br i1 %jz8, label %i72, label %i70

i70:                                              ; preds = %i69
  store i64 0, ptr %r4, align 8
  br label %i71

i71:                                              ; preds = %i70
  br label %i73

i72:                                              ; preds = %i69
  store i64 1, ptr %r4, align 8
  br label %i73

i73:                                              ; preds = %i72, %i71
  br label %i75

i74:                                              ; preds = %i61
  store i64 0, ptr %r4, align 8
  br label %i75

i75:                                              ; preds = %i74, %i73
  %r4.v = load i64, ptr %r4, align 8
  %jz9 = icmp eq i64 %r4.v, 0
  br i1 %jz9, label %i81, label %i76

i76:                                              ; preds = %i75
  %r2.v10 = load i64, ptr %r2, align 8
  store i64 %r2.v10, ptr %r14, align 8
  br label %i77

i77:                                              ; preds = %i76
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r2, align 8
  %guard11 = call i64 @rt_faulted(ptr %0)
  %trip12 = icmp ne i64 %guard11, 0
  br i1 %trip12, label %exit, label %cont13

i78:                                              ; preds = %cont13
  store i64 0, ptr %r13, align 8
  br label %i79

i79:                                              ; preds = %i78
  store i64 0, ptr %r12, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard14 = call i64 @rt_tick(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i81:                                              ; preds = %i75
  store i64 0, ptr %r3, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r2.v17 = load i64, ptr %r2, align 8
  store i64 %r2.v17, ptr %r15, align 8
  br label %i83

i83:                                              ; preds = %i82
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %a0, align 8
  br label %i84

i84:                                              ; preds = %i83
  %guard18 = call i64 @rt_enter(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i85:                                              ; preds = %cont20
  %rr.v23 = load i64, ptr %rr, align 8
  ret i64 %rr.v23

exit:                                             ; preds = %i84, %i80, %i77, %i67, %i64
  ret i64 0

cont:                                             ; preds = %i64
  br label %i65

cont5:                                            ; preds = %i67
  %a0.v6 = load i64, ptr %a0, align 8
  %a1.v7 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.6"(ptr %0, i64 %a0.v6, i64 %a1.v7)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i68

cont13:                                           ; preds = %i77
  br label %i78

cont16:                                           ; preds = %i80
  br label %i55

cont20:                                           ; preds = %i84
  %a0.v21 = load i64, ptr %a0, align 8
  %call22 = call i64 @"$list_first.0"(ptr %0, i64 %a0.v21)
  store i64 %call22, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i85
}

define private i64 @"$option_unwrap_or.22"(ptr %0, i64 %1, i64 %2) {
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
  br label %i87

i87:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i88

i88:                                              ; preds = %i87
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i90

i90:                                              ; preds = %i89
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r5, align 8
  br label %i91

i91:                                              ; preds = %i90
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i92:                                              ; preds = %cont
  store i64 1, ptr %r6, align 8
  br label %i93

i93:                                              ; preds = %i92
  %r4.v = load i64, ptr %r4, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r4.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i94

i94:                                              ; preds = %i93
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i100, label %i95

i95:                                              ; preds = %i94
  %r2.v1 = load i64, ptr %r2, align 8
  store i64 %r2.v1, ptr %r9, align 8
  br label %i96

i96:                                              ; preds = %i95
  %r9.v = load i64, ptr %r9, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i97:                                              ; preds = %cont4
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i98:                                              ; preds = %cont8
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %rr, align 8
  br label %i99

i99:                                              ; preds = %i98
  br label %i101

i100:                                             ; preds = %i94
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %rr, align 8
  br label %i101

i101:                                             ; preds = %i100, %i99
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i97, %i96, %i91
  ret i64 0

cont:                                             ; preds = %i91
  br label %i92

cont4:                                            ; preds = %i96
  br label %i97

cont8:                                            ; preds = %i97
  br label %i98
}

define private i64 @"$option_and_then.26"(ptr %0, i64 %1, i64 %2) {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i103

i103:                                             ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i104

i104:                                             ; preds = %i103
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i105

i105:                                             ; preds = %i104
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i106

i106:                                             ; preds = %i105
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r5, align 8
  br label %i107

i107:                                             ; preds = %i106
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i108:                                             ; preds = %cont
  store i64 1, ptr %r6, align 8
  br label %i109

i109:                                             ; preds = %i108
  %r4.v = load i64, ptr %r4, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r4.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i110

i110:                                             ; preds = %i109
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i120, label %i111

i111:                                             ; preds = %i110
  %r2.v1 = load i64, ptr %r2, align 8
  store i64 %r2.v1, ptr %r9, align 8
  br label %i112

i112:                                             ; preds = %i111
  %r9.v = load i64, ptr %r9, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i113:                                             ; preds = %cont4
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i114:                                             ; preds = %cont8
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r10, align 8
  br label %i115

i115:                                             ; preds = %i114
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r11, align 8
  br label %i116

i116:                                             ; preds = %i115
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a0, align 8
  br label %i117

i117:                                             ; preds = %i116
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a1, align 8
  br label %i118

i118:                                             ; preds = %i117
  %guard9 = call i64 @rt_enter(ptr %0)
  %trip10 = icmp ne i64 %guard9, 0
  br i1 %trip10, label %exit, label %cont11

i119:                                             ; preds = %cont11
  br label %i123

i120:                                             ; preds = %i110
  store i64 0, ptr %r12, align 8
  br label %i121

i121:                                             ; preds = %i120
  store i64 0, ptr %r13, align 8
  br label %i122

i122:                                             ; preds = %i121
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons, ptr %rr, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i123:                                             ; preds = %cont16, %i119
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i122, %i118, %i113, %i112, %i107
  ret i64 0

cont:                                             ; preds = %i107
  br label %i108

cont4:                                            ; preds = %i112
  br label %i113

cont8:                                            ; preds = %i113
  br label %i114

cont11:                                           ; preds = %i118
  %a0.v12 = load i64, ptr %a0, align 8
  %a1.v13 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.6"(ptr %0, i64 %a0.v12, i64 %a1.v13)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i119

cont16:                                           ; preds = %i122
  br label %i123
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i16

i16:                                              ; preds = %i0
  br label %i22

i22:                                              ; preds = %i16
  br label %i51

i51:                                              ; preds = %i22
  br label %i86

i86:                                              ; preds = %i51
  br label %i102

i102:                                             ; preds = %i86
  br label %i124

i124:                                             ; preds = %i102
  store i64 12, ptr %r2, align 8
  br label %i125

i125:                                             ; preds = %i124
  store i64 4, ptr %r4, align 8
  br label %i126

i126:                                             ; preds = %i125
  store i64 0, ptr %r5, align 8
  br label %i127

i127:                                             ; preds = %i126
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i128:                                             ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i129:                                             ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r7, align 8
  br label %i130

i130:                                             ; preds = %i129
  %r7.v = load i64, ptr %r7, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r7.v)
  store i64 %isempty, ptr %r6, align 8
  br label %i131

i131:                                             ; preds = %i130
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i136, label %i132

i132:                                             ; preds = %i131
  store i64 0, ptr %r8, align 8
  br label %i133

i133:                                             ; preds = %i132
  store i64 0, ptr %r9, align 8
  br label %i134

i134:                                             ; preds = %i133
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons5, ptr %r0, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i135:                                             ; preds = %cont8
  br label %i171

i136:                                             ; preds = %i131
  %r1.v9 = load i64, ptr %r1, align 8
  store i64 %r1.v9, ptr %r12, align 8
  br label %i137

i137:                                             ; preds = %i136
  %r12.v = load i64, ptr %r12, align 8
  %isempty10 = call i64 @rt_is_empty(ptr %0, i64 %r12.v)
  store i64 %isempty10, ptr %r11, align 8
  br label %i138

i138:                                             ; preds = %i137
  %r11.v = load i64, ptr %r11, align 8
  %jz11 = icmp eq i64 %r11.v, 0
  br i1 %jz11, label %i141, label %i139

i139:                                             ; preds = %i138
  store i64 0, ptr %r10, align 8
  br label %i140

i140:                                             ; preds = %i139
  br label %i144

i141:                                             ; preds = %i138
  %r1.v12 = load i64, ptr %r1, align 8
  store i64 %r1.v12, ptr %r14, align 8
  br label %i142

i142:                                             ; preds = %i141
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r13, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i143:                                             ; preds = %cont15
  %r13.v = load i64, ptr %r13, align 8
  %isempty16 = call i64 @rt_is_empty(ptr %0, i64 %r13.v)
  store i64 %isempty16, ptr %r10, align 8
  br label %i144

i144:                                             ; preds = %i143, %i140
  %r10.v = load i64, ptr %r10, align 8
  %jz17 = icmp eq i64 %r10.v, 0
  br i1 %jz17, label %i162, label %i145

i145:                                             ; preds = %i144
  %r1.v18 = load i64, ptr %r1, align 8
  store i64 %r1.v18, ptr %r16, align 8
  br label %i146

i146:                                             ; preds = %i145
  %r16.v = load i64, ptr %r16, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head, ptr %r15, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i147:                                             ; preds = %cont21
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %r18, align 8
  br label %i148

i148:                                             ; preds = %i147
  %r18.v = load i64, ptr %r18, align 8
  store i64 %r18.v, ptr %a0, align 8
  br label %i149

i149:                                             ; preds = %i148
  %guard22 = call i64 @rt_enter(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i150:                                             ; preds = %cont24
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r17, align 8
  br label %i151

i151:                                             ; preds = %i150
  %r17.v = load i64, ptr %r17, align 8
  %jz25 = icmp eq i64 %r17.v, 0
  br i1 %jz25, label %i158, label %i152

i152:                                             ; preds = %i151
  store i64 1, ptr %r19, align 8
  br label %i153

i153:                                             ; preds = %i152
  %r15.v26 = load i64, ptr %r15, align 8
  store i64 %r15.v26, ptr %r21, align 8
  br label %i154

i154:                                             ; preds = %i153
  store i64 0, ptr %r22, align 8
  br label %i155

i155:                                             ; preds = %i154
  %r21.v = load i64, ptr %r21, align 8
  %r22.v = load i64, ptr %r22, align 8
  %cons27 = call i64 @rt_cons(ptr %0, i64 %r21.v, i64 %r22.v)
  store i64 %cons27, ptr %r20, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i156:                                             ; preds = %cont30
  %r19.v = load i64, ptr %r19, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cons31 = call i64 @rt_cons(ptr %0, i64 %r19.v, i64 %r20.v)
  store i64 %cons31, ptr %r0, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i157:                                             ; preds = %cont34
  br label %i161

i158:                                             ; preds = %i151
  store i64 0, ptr %r23, align 8
  br label %i159

i159:                                             ; preds = %i158
  store i64 0, ptr %r24, align 8
  br label %i160

i160:                                             ; preds = %i159
  %r23.v = load i64, ptr %r23, align 8
  %r24.v = load i64, ptr %r24, align 8
  %cons35 = call i64 @rt_cons(ptr %0, i64 %r23.v, i64 %r24.v)
  store i64 %cons35, ptr %r0, align 8
  %guard36 = call i64 @rt_faulted(ptr %0)
  %trip37 = icmp ne i64 %guard36, 0
  br i1 %trip37, label %exit, label %cont38

i161:                                             ; preds = %cont38, %i157
  br label %i171

i162:                                             ; preds = %i144
  %r1.v39 = load i64, ptr %r1, align 8
  store i64 %r1.v39, ptr %r25, align 8
  br label %i163

i163:                                             ; preds = %i162
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r26, align 8
  br label %i164

i164:                                             ; preds = %i163
  store i64 0, ptr %r28, align 8
  br label %i165

i165:                                             ; preds = %i164
  store i64 0, ptr %r29, align 8
  br label %i166

i166:                                             ; preds = %i165
  %r28.v = load i64, ptr %r28, align 8
  %r29.v = load i64, ptr %r29, align 8
  %cons40 = call i64 @rt_cons(ptr %0, i64 %r28.v, i64 %r29.v)
  store i64 %cons40, ptr %r27, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i167:                                             ; preds = %cont43
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %a0, align 8
  br label %i168

i168:                                             ; preds = %i167
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %a1, align 8
  br label %i169

i169:                                             ; preds = %i168
  %guard44 = call i64 @rt_enter(ptr %0)
  %trip45 = icmp ne i64 %guard44, 0
  br i1 %trip45, label %exit, label %cont46

i170:                                             ; preds = %cont46
  %rr.v49 = load i64, ptr %rr, align 8
  store i64 %rr.v49, ptr %r0, align 8
  br label %i171

i171:                                             ; preds = %i170, %i161, %i135
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r32, align 8
  br label %i172

i172:                                             ; preds = %i171
  store i64 1, ptr %r34, align 8
  br label %i173

i173:                                             ; preds = %i172
  store i64 0, ptr %r35, align 8
  br label %i174

i174:                                             ; preds = %i173
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons50 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons50, ptr %r33, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i175:                                             ; preds = %cont53
  %r32.v = load i64, ptr %r32, align 8
  store i64 %r32.v, ptr %a0, align 8
  br label %i176

i176:                                             ; preds = %i175
  %r33.v = load i64, ptr %r33, align 8
  store i64 %r33.v, ptr %a1, align 8
  br label %i177

i177:                                             ; preds = %i176
  %guard54 = call i64 @rt_enter(ptr %0)
  %trip55 = icmp ne i64 %guard54, 0
  br i1 %trip55, label %exit, label %cont56

i178:                                             ; preds = %cont56
  %rr.v60 = load i64, ptr %rr, align 8
  store i64 %rr.v60, ptr %r30, align 8
  br label %i179

i179:                                             ; preds = %i178
  store i64 0, ptr %r31, align 8
  br label %i180

i180:                                             ; preds = %i179
  %r30.v = load i64, ptr %r30, align 8
  store i64 %r30.v, ptr %a0, align 8
  br label %i181

i181:                                             ; preds = %i180
  %r31.v = load i64, ptr %r31, align 8
  store i64 %r31.v, ptr %a1, align 8
  br label %i182

i182:                                             ; preds = %i181
  %guard61 = call i64 @rt_enter(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i183:                                             ; preds = %cont63
  %rr.v67 = load i64, ptr %rr, align 8
  ret i64 %rr.v67

exit:                                             ; preds = %i182, %i177, %i174, %i169, %i166, %i160, %i156, %i155, %i149, %i146, %i142, %i134, %i128, %i127
  ret i64 0

cont:                                             ; preds = %i127
  br label %i128

cont4:                                            ; preds = %i128
  br label %i129

cont8:                                            ; preds = %i134
  br label %i135

cont15:                                           ; preds = %i142
  br label %i143

cont21:                                           ; preds = %i146
  br label %i147

cont24:                                           ; preds = %i149
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @big.4(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i150

cont30:                                           ; preds = %i155
  br label %i156

cont34:                                           ; preds = %i156
  br label %i157

cont38:                                           ; preds = %i160
  br label %i161

cont43:                                           ; preds = %i166
  br label %i167

cont46:                                           ; preds = %i169
  %a0.v47 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call48 = call i64 @"$list_find.12"(ptr %0, i64 %a0.v47, i64 %a1.v)
  store i64 %call48, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i170

cont53:                                           ; preds = %i174
  br label %i175

cont56:                                           ; preds = %i177
  %a0.v57 = load i64, ptr %a0, align 8
  %a1.v58 = load i64, ptr %a1, align 8
  %call59 = call i64 @"$option_and_then.26"(ptr %0, i64 %a0.v57, i64 %a1.v58)
  store i64 %call59, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i178

cont63:                                           ; preds = %i182
  %a0.v64 = load i64, ptr %a0, align 8
  %a1.v65 = load i64, ptr %a1, align 8
  %call66 = call i64 @"$option_unwrap_or.22"(ptr %0, i64 %a0.v64, i64 %a1.v65)
  store i64 %call66, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i183
}

; Function Attrs: optsize
define private i64 @"$list_first.0"(ptr %0, i64 %1) #1 {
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
  br i1 %jz, label %i9, label %i5

i5:                                               ; preds = %i4
  store i64 0, ptr %r3, align 8
  br label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %r4, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r4.v)
  store i64 %cons, ptr %rr, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i8:                                               ; preds = %cont
  br label %i15

i9:                                               ; preds = %i4
  store i64 1, ptr %r5, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r8, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r8.v = load i64, ptr %r8, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head, ptr %r7, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  store i64 0, ptr %r9, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r7.v = load i64, ptr %r7, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r9.v)
  store i64 %cons5, ptr %r6, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i14:                                              ; preds = %cont8
  %r5.v = load i64, ptr %r5, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r6.v)
  store i64 %cons9, ptr %rr, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i15:                                              ; preds = %cont12, %i8
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i14, %i13, %i11, %i7
  ret i64 0

cont:                                             ; preds = %i7
  br label %i8

cont4:                                            ; preds = %i11
  br label %i12

cont8:                                            ; preds = %i13
  br label %i14

cont12:                                           ; preds = %i14
  br label %i15
}

; Function Attrs: optsize
define private i64 @big.4(ptr %0, i64 %1) #1 {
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
  br label %i17

i17:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r1, align 8
  br label %i19

i19:                                              ; preds = %i18
  store i64 10, ptr %r2, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cmp = icmp sgt i64 %r1.v, %r2.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %rr, align 8
  br label %i21

i21:                                              ; preds = %i20
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; No predecessors!
  ret i64 0
}

; Function Attrs: optsize
define private i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i23

i23:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i24

i24:                                              ; preds = %i23
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i27:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i34, label %i30

i30:                                              ; preds = %i29
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i33:                                              ; preds = %cont3
  br label %i50

i34:                                              ; preds = %i29
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r9, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r9.v = load i64, ptr %r9, align 8
  %head6 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head6, ptr %r8, align 8
  %guard7 = call i64 @rt_faulted(ptr %0)
  %trip8 = icmp ne i64 %guard7, 0
  br i1 %trip8, label %exit, label %cont9

i36:                                              ; preds = %cont9
  store i64 1, ptr %r10, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r8.v = load i64, ptr %r8, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cmp10 = icmp eq i64 %r8.v, %r10.v
  %cmpw11 = zext i1 %cmp10 to i64
  store i64 %cmpw11, ptr %r7, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r7.v = load i64, ptr %r7, align 8
  %jz12 = icmp eq i64 %r7.v, 0
  br i1 %jz12, label %i48, label %i39

i39:                                              ; preds = %i38
  %r1.v13 = load i64, ptr %r1, align 8
  store i64 %r1.v13, ptr %r11, align 8
  br label %i40

i40:                                              ; preds = %i39
  store i64 1, ptr %r12, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %r15, align 8
  br label %i42

i42:                                              ; preds = %i41
  store i64 3, ptr %r16, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r15.v, i64 %r16.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i44:                                              ; preds = %cont14
  store i64 0, ptr %r17, align 8
  br label %i45

i45:                                              ; preds = %i44
  %r14.v = load i64, ptr %r14, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r17.v)
  store i64 %cons, ptr %r13, align 8
  %guard16 = call i64 @rt_faulted(ptr %0)
  %trip17 = icmp ne i64 %guard16, 0
  br i1 %trip17, label %exit, label %cont18

i46:                                              ; preds = %cont18
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons19 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons19, ptr %rr, align 8
  %guard20 = call i64 @rt_faulted(ptr %0)
  %trip21 = icmp ne i64 %guard20, 0
  br i1 %trip21, label %exit, label %cont22

i47:                                              ; preds = %cont22
  br label %i50

i48:                                              ; preds = %i38
  store i64 0, ptr %r18, align 8
  br label %i49

i49:                                              ; preds = %i48
  %r18.v = load i64, ptr %r18, align 8
  %head23 = call i64 @rt_head(ptr %0, i64 %r18.v)
  store i64 %head23, ptr %rr, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i50:                                              ; preds = %cont26, %i47, %i33
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i49, %i46, %i45, %trap, %i35, %i32, %i26
  ret i64 0

cont:                                             ; preds = %i26
  br label %i27

cont3:                                            ; preds = %i32
  %a0.v4 = load i64, ptr %a0, align 8
  %call = call i64 @big.4(ptr %0, i64 %a0.v4)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i33

cont9:                                            ; preds = %i35
  br label %i36

trap:                                             ; preds = %i43
  %trap15 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont14:                                           ; preds = %i43
  store i64 %res, ptr %r14, align 8
  br label %i44

cont18:                                           ; preds = %i45
  br label %i46

cont22:                                           ; preds = %i46
  br label %i47

cont26:                                           ; preds = %i49
  br label %i50
}

; Function Attrs: optsize
define private i64 @"$list_find.12"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i52

i52:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i53

i53:                                              ; preds = %i52
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i55

i55:                                              ; preds = %cont16, %i54
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r7, align 8
  br label %i56

i56:                                              ; preds = %i55
  %r7.v = load i64, ptr %r7, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r7.v)
  store i64 %isempty, ptr %r6, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i60, label %i58

i58:                                              ; preds = %i57
  store i64 0, ptr %r5, align 8
  br label %i59

i59:                                              ; preds = %i58
  br label %i61

i60:                                              ; preds = %i57
  store i64 1, ptr %r5, align 8
  br label %i61

i61:                                              ; preds = %i60, %i59
  %r5.v = load i64, ptr %r5, align 8
  %jz1 = icmp eq i64 %r5.v, 0
  br i1 %jz1, label %i74, label %i62

i62:                                              ; preds = %i61
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r9, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r2.v2 = load i64, ptr %r2, align 8
  store i64 %r2.v2, ptr %r11, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r11.v = load i64, ptr %r11, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r11.v)
  store i64 %head, ptr %r10, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i65:                                              ; preds = %cont
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i66

i66:                                              ; preds = %i65
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i67

i67:                                              ; preds = %i66
  %guard3 = call i64 @rt_enter(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i68:                                              ; preds = %cont5
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r8, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r8.v = load i64, ptr %r8, align 8
  %jz8 = icmp eq i64 %r8.v, 0
  br i1 %jz8, label %i72, label %i70

i70:                                              ; preds = %i69
  store i64 0, ptr %r4, align 8
  br label %i71

i71:                                              ; preds = %i70
  br label %i73

i72:                                              ; preds = %i69
  store i64 1, ptr %r4, align 8
  br label %i73

i73:                                              ; preds = %i72, %i71
  br label %i75

i74:                                              ; preds = %i61
  store i64 0, ptr %r4, align 8
  br label %i75

i75:                                              ; preds = %i74, %i73
  %r4.v = load i64, ptr %r4, align 8
  %jz9 = icmp eq i64 %r4.v, 0
  br i1 %jz9, label %i81, label %i76

i76:                                              ; preds = %i75
  %r2.v10 = load i64, ptr %r2, align 8
  store i64 %r2.v10, ptr %r14, align 8
  br label %i77

i77:                                              ; preds = %i76
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r2, align 8
  %guard11 = call i64 @rt_faulted(ptr %0)
  %trip12 = icmp ne i64 %guard11, 0
  br i1 %trip12, label %exit, label %cont13

i78:                                              ; preds = %cont13
  store i64 0, ptr %r13, align 8
  br label %i79

i79:                                              ; preds = %i78
  store i64 0, ptr %r12, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard14 = call i64 @rt_tick(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i81:                                              ; preds = %i75
  store i64 0, ptr %r3, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r2.v17 = load i64, ptr %r2, align 8
  store i64 %r2.v17, ptr %r15, align 8
  br label %i83

i83:                                              ; preds = %i82
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %a0, align 8
  br label %i84

i84:                                              ; preds = %i83
  %guard18 = call i64 @rt_enter(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i85:                                              ; preds = %cont20
  %rr.v23 = load i64, ptr %rr, align 8
  ret i64 %rr.v23

exit:                                             ; preds = %i84, %i80, %i77, %i67, %i64
  ret i64 0

cont:                                             ; preds = %i64
  br label %i65

cont5:                                            ; preds = %i67
  %a0.v6 = load i64, ptr %a0, align 8
  %a1.v7 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.6"(ptr %0, i64 %a0.v6, i64 %a1.v7)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i68

cont13:                                           ; preds = %i77
  br label %i78

cont16:                                           ; preds = %i80
  br label %i55

cont20:                                           ; preds = %i84
  %a0.v21 = load i64, ptr %a0, align 8
  %call22 = call i64 @"$list_first.0"(ptr %0, i64 %a0.v21)
  store i64 %call22, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i85
}

; Function Attrs: optsize
define private i64 @"$option_unwrap_or.22"(ptr %0, i64 %1, i64 %2) #1 {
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
  br label %i87

i87:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i88

i88:                                              ; preds = %i87
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i90

i90:                                              ; preds = %i89
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r5, align 8
  br label %i91

i91:                                              ; preds = %i90
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i92:                                              ; preds = %cont
  store i64 1, ptr %r6, align 8
  br label %i93

i93:                                              ; preds = %i92
  %r4.v = load i64, ptr %r4, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r4.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i94

i94:                                              ; preds = %i93
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i100, label %i95

i95:                                              ; preds = %i94
  %r2.v1 = load i64, ptr %r2, align 8
  store i64 %r2.v1, ptr %r9, align 8
  br label %i96

i96:                                              ; preds = %i95
  %r9.v = load i64, ptr %r9, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i97:                                              ; preds = %cont4
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i98:                                              ; preds = %cont8
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %rr, align 8
  br label %i99

i99:                                              ; preds = %i98
  br label %i101

i100:                                             ; preds = %i94
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %rr, align 8
  br label %i101

i101:                                             ; preds = %i100, %i99
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i97, %i96, %i91
  ret i64 0

cont:                                             ; preds = %i91
  br label %i92

cont4:                                            ; preds = %i96
  br label %i97

cont8:                                            ; preds = %i97
  br label %i98
}

; Function Attrs: optsize
define private i64 @"$option_and_then.26"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i103

i103:                                             ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i104

i104:                                             ; preds = %i103
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i105

i105:                                             ; preds = %i104
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i106

i106:                                             ; preds = %i105
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r5, align 8
  br label %i107

i107:                                             ; preds = %i106
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i108:                                             ; preds = %cont
  store i64 1, ptr %r6, align 8
  br label %i109

i109:                                             ; preds = %i108
  %r4.v = load i64, ptr %r4, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r4.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i110

i110:                                             ; preds = %i109
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i120, label %i111

i111:                                             ; preds = %i110
  %r2.v1 = load i64, ptr %r2, align 8
  store i64 %r2.v1, ptr %r9, align 8
  br label %i112

i112:                                             ; preds = %i111
  %r9.v = load i64, ptr %r9, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i113:                                             ; preds = %cont4
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i114:                                             ; preds = %cont8
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r10, align 8
  br label %i115

i115:                                             ; preds = %i114
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r11, align 8
  br label %i116

i116:                                             ; preds = %i115
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a0, align 8
  br label %i117

i117:                                             ; preds = %i116
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a1, align 8
  br label %i118

i118:                                             ; preds = %i117
  %guard9 = call i64 @rt_enter(ptr %0)
  %trip10 = icmp ne i64 %guard9, 0
  br i1 %trip10, label %exit, label %cont11

i119:                                             ; preds = %cont11
  br label %i123

i120:                                             ; preds = %i110
  store i64 0, ptr %r12, align 8
  br label %i121

i121:                                             ; preds = %i120
  store i64 0, ptr %r13, align 8
  br label %i122

i122:                                             ; preds = %i121
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons, ptr %rr, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i123:                                             ; preds = %cont16, %i119
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i122, %i118, %i113, %i112, %i107
  ret i64 0

cont:                                             ; preds = %i107
  br label %i108

cont4:                                            ; preds = %i112
  br label %i113

cont8:                                            ; preds = %i113
  br label %i114

cont11:                                           ; preds = %i118
  %a0.v12 = load i64, ptr %a0, align 8
  %a1.v13 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.6"(ptr %0, i64 %a0.v12, i64 %a1.v13)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i119

cont16:                                           ; preds = %i122
  br label %i123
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i0

i0:                                               ; preds = %prologue
  br label %i16

i16:                                              ; preds = %i0
  br label %i22

i22:                                              ; preds = %i16
  br label %i51

i51:                                              ; preds = %i22
  br label %i86

i86:                                              ; preds = %i51
  br label %i102

i102:                                             ; preds = %i86
  br label %i124

i124:                                             ; preds = %i102
  store i64 12, ptr %r2, align 8
  br label %i125

i125:                                             ; preds = %i124
  store i64 4, ptr %r4, align 8
  br label %i126

i126:                                             ; preds = %i125
  store i64 0, ptr %r5, align 8
  br label %i127

i127:                                             ; preds = %i126
  %r4.v = load i64, ptr %r4, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r4.v, i64 %r5.v)
  store i64 %cons, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i128:                                             ; preds = %cont
  %r2.v = load i64, ptr %r2, align 8
  %r3.v = load i64, ptr %r3, align 8
  %cons1 = call i64 @rt_cons(ptr %0, i64 %r2.v, i64 %r3.v)
  store i64 %cons1, ptr %r1, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i129:                                             ; preds = %cont4
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r7, align 8
  br label %i130

i130:                                             ; preds = %i129
  %r7.v = load i64, ptr %r7, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r7.v)
  store i64 %isempty, ptr %r6, align 8
  br label %i131

i131:                                             ; preds = %i130
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i136, label %i132

i132:                                             ; preds = %i131
  store i64 0, ptr %r8, align 8
  br label %i133

i133:                                             ; preds = %i132
  store i64 0, ptr %r9, align 8
  br label %i134

i134:                                             ; preds = %i133
  %r8.v = load i64, ptr %r8, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r8.v, i64 %r9.v)
  store i64 %cons5, ptr %r0, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i135:                                             ; preds = %cont8
  br label %i171

i136:                                             ; preds = %i131
  %r1.v9 = load i64, ptr %r1, align 8
  store i64 %r1.v9, ptr %r12, align 8
  br label %i137

i137:                                             ; preds = %i136
  %r12.v = load i64, ptr %r12, align 8
  %isempty10 = call i64 @rt_is_empty(ptr %0, i64 %r12.v)
  store i64 %isempty10, ptr %r11, align 8
  br label %i138

i138:                                             ; preds = %i137
  %r11.v = load i64, ptr %r11, align 8
  %jz11 = icmp eq i64 %r11.v, 0
  br i1 %jz11, label %i141, label %i139

i139:                                             ; preds = %i138
  store i64 0, ptr %r10, align 8
  br label %i140

i140:                                             ; preds = %i139
  br label %i144

i141:                                             ; preds = %i138
  %r1.v12 = load i64, ptr %r1, align 8
  store i64 %r1.v12, ptr %r14, align 8
  br label %i142

i142:                                             ; preds = %i141
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r13, align 8
  %guard13 = call i64 @rt_faulted(ptr %0)
  %trip14 = icmp ne i64 %guard13, 0
  br i1 %trip14, label %exit, label %cont15

i143:                                             ; preds = %cont15
  %r13.v = load i64, ptr %r13, align 8
  %isempty16 = call i64 @rt_is_empty(ptr %0, i64 %r13.v)
  store i64 %isempty16, ptr %r10, align 8
  br label %i144

i144:                                             ; preds = %i143, %i140
  %r10.v = load i64, ptr %r10, align 8
  %jz17 = icmp eq i64 %r10.v, 0
  br i1 %jz17, label %i162, label %i145

i145:                                             ; preds = %i144
  %r1.v18 = load i64, ptr %r1, align 8
  store i64 %r1.v18, ptr %r16, align 8
  br label %i146

i146:                                             ; preds = %i145
  %r16.v = load i64, ptr %r16, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r16.v)
  store i64 %head, ptr %r15, align 8
  %guard19 = call i64 @rt_faulted(ptr %0)
  %trip20 = icmp ne i64 %guard19, 0
  br i1 %trip20, label %exit, label %cont21

i147:                                             ; preds = %cont21
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %r18, align 8
  br label %i148

i148:                                             ; preds = %i147
  %r18.v = load i64, ptr %r18, align 8
  store i64 %r18.v, ptr %a0, align 8
  br label %i149

i149:                                             ; preds = %i148
  %guard22 = call i64 @rt_enter(ptr %0)
  %trip23 = icmp ne i64 %guard22, 0
  br i1 %trip23, label %exit, label %cont24

i150:                                             ; preds = %cont24
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r17, align 8
  br label %i151

i151:                                             ; preds = %i150
  %r17.v = load i64, ptr %r17, align 8
  %jz25 = icmp eq i64 %r17.v, 0
  br i1 %jz25, label %i158, label %i152

i152:                                             ; preds = %i151
  store i64 1, ptr %r19, align 8
  br label %i153

i153:                                             ; preds = %i152
  %r15.v26 = load i64, ptr %r15, align 8
  store i64 %r15.v26, ptr %r21, align 8
  br label %i154

i154:                                             ; preds = %i153
  store i64 0, ptr %r22, align 8
  br label %i155

i155:                                             ; preds = %i154
  %r21.v = load i64, ptr %r21, align 8
  %r22.v = load i64, ptr %r22, align 8
  %cons27 = call i64 @rt_cons(ptr %0, i64 %r21.v, i64 %r22.v)
  store i64 %cons27, ptr %r20, align 8
  %guard28 = call i64 @rt_faulted(ptr %0)
  %trip29 = icmp ne i64 %guard28, 0
  br i1 %trip29, label %exit, label %cont30

i156:                                             ; preds = %cont30
  %r19.v = load i64, ptr %r19, align 8
  %r20.v = load i64, ptr %r20, align 8
  %cons31 = call i64 @rt_cons(ptr %0, i64 %r19.v, i64 %r20.v)
  store i64 %cons31, ptr %r0, align 8
  %guard32 = call i64 @rt_faulted(ptr %0)
  %trip33 = icmp ne i64 %guard32, 0
  br i1 %trip33, label %exit, label %cont34

i157:                                             ; preds = %cont34
  br label %i161

i158:                                             ; preds = %i151
  store i64 0, ptr %r23, align 8
  br label %i159

i159:                                             ; preds = %i158
  store i64 0, ptr %r24, align 8
  br label %i160

i160:                                             ; preds = %i159
  %r23.v = load i64, ptr %r23, align 8
  %r24.v = load i64, ptr %r24, align 8
  %cons35 = call i64 @rt_cons(ptr %0, i64 %r23.v, i64 %r24.v)
  store i64 %cons35, ptr %r0, align 8
  %guard36 = call i64 @rt_faulted(ptr %0)
  %trip37 = icmp ne i64 %guard36, 0
  br i1 %trip37, label %exit, label %cont38

i161:                                             ; preds = %cont38, %i157
  br label %i171

i162:                                             ; preds = %i144
  %r1.v39 = load i64, ptr %r1, align 8
  store i64 %r1.v39, ptr %r25, align 8
  br label %i163

i163:                                             ; preds = %i162
  %r25.v = load i64, ptr %r25, align 8
  store i64 %r25.v, ptr %r26, align 8
  br label %i164

i164:                                             ; preds = %i163
  store i64 0, ptr %r28, align 8
  br label %i165

i165:                                             ; preds = %i164
  store i64 0, ptr %r29, align 8
  br label %i166

i166:                                             ; preds = %i165
  %r28.v = load i64, ptr %r28, align 8
  %r29.v = load i64, ptr %r29, align 8
  %cons40 = call i64 @rt_cons(ptr %0, i64 %r28.v, i64 %r29.v)
  store i64 %cons40, ptr %r27, align 8
  %guard41 = call i64 @rt_faulted(ptr %0)
  %trip42 = icmp ne i64 %guard41, 0
  br i1 %trip42, label %exit, label %cont43

i167:                                             ; preds = %cont43
  %r26.v = load i64, ptr %r26, align 8
  store i64 %r26.v, ptr %a0, align 8
  br label %i168

i168:                                             ; preds = %i167
  %r27.v = load i64, ptr %r27, align 8
  store i64 %r27.v, ptr %a1, align 8
  br label %i169

i169:                                             ; preds = %i168
  %guard44 = call i64 @rt_enter(ptr %0)
  %trip45 = icmp ne i64 %guard44, 0
  br i1 %trip45, label %exit, label %cont46

i170:                                             ; preds = %cont46
  %rr.v49 = load i64, ptr %rr, align 8
  store i64 %rr.v49, ptr %r0, align 8
  br label %i171

i171:                                             ; preds = %i170, %i161, %i135
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r32, align 8
  br label %i172

i172:                                             ; preds = %i171
  store i64 1, ptr %r34, align 8
  br label %i173

i173:                                             ; preds = %i172
  store i64 0, ptr %r35, align 8
  br label %i174

i174:                                             ; preds = %i173
  %r34.v = load i64, ptr %r34, align 8
  %r35.v = load i64, ptr %r35, align 8
  %cons50 = call i64 @rt_cons(ptr %0, i64 %r34.v, i64 %r35.v)
  store i64 %cons50, ptr %r33, align 8
  %guard51 = call i64 @rt_faulted(ptr %0)
  %trip52 = icmp ne i64 %guard51, 0
  br i1 %trip52, label %exit, label %cont53

i175:                                             ; preds = %cont53
  %r32.v = load i64, ptr %r32, align 8
  store i64 %r32.v, ptr %a0, align 8
  br label %i176

i176:                                             ; preds = %i175
  %r33.v = load i64, ptr %r33, align 8
  store i64 %r33.v, ptr %a1, align 8
  br label %i177

i177:                                             ; preds = %i176
  %guard54 = call i64 @rt_enter(ptr %0)
  %trip55 = icmp ne i64 %guard54, 0
  br i1 %trip55, label %exit, label %cont56

i178:                                             ; preds = %cont56
  %rr.v60 = load i64, ptr %rr, align 8
  store i64 %rr.v60, ptr %r30, align 8
  br label %i179

i179:                                             ; preds = %i178
  store i64 0, ptr %r31, align 8
  br label %i180

i180:                                             ; preds = %i179
  %r30.v = load i64, ptr %r30, align 8
  store i64 %r30.v, ptr %a0, align 8
  br label %i181

i181:                                             ; preds = %i180
  %r31.v = load i64, ptr %r31, align 8
  store i64 %r31.v, ptr %a1, align 8
  br label %i182

i182:                                             ; preds = %i181
  %guard61 = call i64 @rt_enter(ptr %0)
  %trip62 = icmp ne i64 %guard61, 0
  br i1 %trip62, label %exit, label %cont63

i183:                                             ; preds = %cont63
  %rr.v67 = load i64, ptr %rr, align 8
  ret i64 %rr.v67

exit:                                             ; preds = %i182, %i177, %i174, %i169, %i166, %i160, %i156, %i155, %i149, %i146, %i142, %i134, %i128, %i127
  ret i64 0

cont:                                             ; preds = %i127
  br label %i128

cont4:                                            ; preds = %i128
  br label %i129

cont8:                                            ; preds = %i134
  br label %i135

cont15:                                           ; preds = %i142
  br label %i143

cont21:                                           ; preds = %i146
  br label %i147

cont24:                                           ; preds = %i149
  %a0.v = load i64, ptr %a0, align 8
  %call = call i64 @big.4(ptr %0, i64 %a0.v)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i150

cont30:                                           ; preds = %i155
  br label %i156

cont34:                                           ; preds = %i156
  br label %i157

cont38:                                           ; preds = %i160
  br label %i161

cont43:                                           ; preds = %i166
  br label %i167

cont46:                                           ; preds = %i169
  %a0.v47 = load i64, ptr %a0, align 8
  %a1.v = load i64, ptr %a1, align 8
  %call48 = call i64 @"$list_find.12"(ptr %0, i64 %a0.v47, i64 %a1.v)
  store i64 %call48, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i170

cont53:                                           ; preds = %i174
  br label %i175

cont56:                                           ; preds = %i177
  %a0.v57 = load i64, ptr %a0, align 8
  %a1.v58 = load i64, ptr %a1, align 8
  %call59 = call i64 @"$option_and_then.26"(ptr %0, i64 %a0.v57, i64 %a1.v58)
  store i64 %call59, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i178

cont63:                                           ; preds = %i182
  %a0.v64 = load i64, ptr %a0, align 8
  %a1.v65 = load i64, ptr %a1, align 8
  %call66 = call i64 @"$option_unwrap_or.22"(ptr %0, i64 %a0.v64, i64 %a1.v65)
  store i64 %call66, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i183
}

; Function Attrs: minsize optsize
define private i64 @"$list_first.0"(ptr %0, i64 %1) #1 {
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
  br i1 %jz, label %i9, label %i5

i5:                                               ; preds = %i4
  store i64 0, ptr %r3, align 8
  br label %i6

i6:                                               ; preds = %i5
  store i64 0, ptr %r4, align 8
  br label %i7

i7:                                               ; preds = %i6
  %r3.v = load i64, ptr %r3, align 8
  %r4.v = load i64, ptr %r4, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r3.v, i64 %r4.v)
  store i64 %cons, ptr %rr, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i8:                                               ; preds = %cont
  br label %i15

i9:                                               ; preds = %i4
  store i64 1, ptr %r5, align 8
  br label %i10

i10:                                              ; preds = %i9
  %r0.v1 = load i64, ptr %r0, align 8
  store i64 %r0.v1, ptr %r8, align 8
  br label %i11

i11:                                              ; preds = %i10
  %r8.v = load i64, ptr %r8, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head, ptr %r7, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i12:                                              ; preds = %cont4
  store i64 0, ptr %r9, align 8
  br label %i13

i13:                                              ; preds = %i12
  %r7.v = load i64, ptr %r7, align 8
  %r9.v = load i64, ptr %r9, align 8
  %cons5 = call i64 @rt_cons(ptr %0, i64 %r7.v, i64 %r9.v)
  store i64 %cons5, ptr %r6, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i14:                                              ; preds = %cont8
  %r5.v = load i64, ptr %r5, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cons9 = call i64 @rt_cons(ptr %0, i64 %r5.v, i64 %r6.v)
  store i64 %cons9, ptr %rr, align 8
  %guard10 = call i64 @rt_faulted(ptr %0)
  %trip11 = icmp ne i64 %guard10, 0
  br i1 %trip11, label %exit, label %cont12

i15:                                              ; preds = %cont12, %i8
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i14, %i13, %i11, %i7
  ret i64 0

cont:                                             ; preds = %i7
  br label %i8

cont4:                                            ; preds = %i11
  br label %i12

cont8:                                            ; preds = %i13
  br label %i14

cont12:                                           ; preds = %i14
  br label %i15
}

; Function Attrs: minsize optsize
define private i64 @big.4(ptr %0, i64 %1) #1 {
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
  br label %i17

i17:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i18

i18:                                              ; preds = %i17
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r1, align 8
  br label %i19

i19:                                              ; preds = %i18
  store i64 10, ptr %r2, align 8
  br label %i20

i20:                                              ; preds = %i19
  %r1.v = load i64, ptr %r1, align 8
  %r2.v = load i64, ptr %r2, align 8
  %cmp = icmp sgt i64 %r1.v, %r2.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %rr, align 8
  br label %i21

i21:                                              ; preds = %i20
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; No predecessors!
  ret i64 0
}

; Function Attrs: minsize optsize
define private i64 @"$apply1.6"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i23

i23:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i24

i24:                                              ; preds = %i23
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i25

i25:                                              ; preds = %i24
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r4, align 8
  br label %i26

i26:                                              ; preds = %i25
  %r4.v = load i64, ptr %r4, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r4.v)
  store i64 %head, ptr %r3, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i27:                                              ; preds = %cont
  store i64 0, ptr %r5, align 8
  br label %i28

i28:                                              ; preds = %i27
  %r3.v = load i64, ptr %r3, align 8
  %r5.v = load i64, ptr %r5, align 8
  %cmp = icmp eq i64 %r3.v, %r5.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r2, align 8
  br label %i29

i29:                                              ; preds = %i28
  %r2.v = load i64, ptr %r2, align 8
  %jz = icmp eq i64 %r2.v, 0
  br i1 %jz, label %i34, label %i30

i30:                                              ; preds = %i29
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r6, align 8
  br label %i31

i31:                                              ; preds = %i30
  %r6.v = load i64, ptr %r6, align 8
  store i64 %r6.v, ptr %a0, align 8
  br label %i32

i32:                                              ; preds = %i31
  %guard1 = call i64 @rt_enter(ptr %0)
  %trip2 = icmp ne i64 %guard1, 0
  br i1 %trip2, label %exit, label %cont3

i33:                                              ; preds = %cont3
  br label %i50

i34:                                              ; preds = %i29
  %r0.v5 = load i64, ptr %r0, align 8
  store i64 %r0.v5, ptr %r9, align 8
  br label %i35

i35:                                              ; preds = %i34
  %r9.v = load i64, ptr %r9, align 8
  %head6 = call i64 @rt_head(ptr %0, i64 %r9.v)
  store i64 %head6, ptr %r8, align 8
  %guard7 = call i64 @rt_faulted(ptr %0)
  %trip8 = icmp ne i64 %guard7, 0
  br i1 %trip8, label %exit, label %cont9

i36:                                              ; preds = %cont9
  store i64 1, ptr %r10, align 8
  br label %i37

i37:                                              ; preds = %i36
  %r8.v = load i64, ptr %r8, align 8
  %r10.v = load i64, ptr %r10, align 8
  %cmp10 = icmp eq i64 %r8.v, %r10.v
  %cmpw11 = zext i1 %cmp10 to i64
  store i64 %cmpw11, ptr %r7, align 8
  br label %i38

i38:                                              ; preds = %i37
  %r7.v = load i64, ptr %r7, align 8
  %jz12 = icmp eq i64 %r7.v, 0
  br i1 %jz12, label %i48, label %i39

i39:                                              ; preds = %i38
  %r1.v13 = load i64, ptr %r1, align 8
  store i64 %r1.v13, ptr %r11, align 8
  br label %i40

i40:                                              ; preds = %i39
  store i64 1, ptr %r12, align 8
  br label %i41

i41:                                              ; preds = %i40
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %r15, align 8
  br label %i42

i42:                                              ; preds = %i41
  store i64 3, ptr %r16, align 8
  br label %i43

i43:                                              ; preds = %i42
  %r15.v = load i64, ptr %r15, align 8
  %r16.v = load i64, ptr %r16, align 8
  %addo = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %r15.v, i64 %r16.v)
  %res = extractvalue { i64, i1 } %addo, 0
  %ovf = extractvalue { i64, i1 } %addo, 1
  br i1 %ovf, label %trap, label %cont14

i44:                                              ; preds = %cont14
  store i64 0, ptr %r17, align 8
  br label %i45

i45:                                              ; preds = %i44
  %r14.v = load i64, ptr %r14, align 8
  %r17.v = load i64, ptr %r17, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r14.v, i64 %r17.v)
  store i64 %cons, ptr %r13, align 8
  %guard16 = call i64 @rt_faulted(ptr %0)
  %trip17 = icmp ne i64 %guard16, 0
  br i1 %trip17, label %exit, label %cont18

i46:                                              ; preds = %cont18
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons19 = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons19, ptr %rr, align 8
  %guard20 = call i64 @rt_faulted(ptr %0)
  %trip21 = icmp ne i64 %guard20, 0
  br i1 %trip21, label %exit, label %cont22

i47:                                              ; preds = %cont22
  br label %i50

i48:                                              ; preds = %i38
  store i64 0, ptr %r18, align 8
  br label %i49

i49:                                              ; preds = %i48
  %r18.v = load i64, ptr %r18, align 8
  %head23 = call i64 @rt_head(ptr %0, i64 %r18.v)
  store i64 %head23, ptr %rr, align 8
  %guard24 = call i64 @rt_faulted(ptr %0)
  %trip25 = icmp ne i64 %guard24, 0
  br i1 %trip25, label %exit, label %cont26

i50:                                              ; preds = %cont26, %i47, %i33
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i49, %i46, %i45, %trap, %i35, %i32, %i26
  ret i64 0

cont:                                             ; preds = %i26
  br label %i27

cont3:                                            ; preds = %i32
  %a0.v4 = load i64, ptr %a0, align 8
  %call = call i64 @big.4(ptr %0, i64 %a0.v4)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i33

cont9:                                            ; preds = %i35
  br label %i36

trap:                                             ; preds = %i43
  %trap15 = call i64 @rt_trap(ptr %0, i64 0)
  br label %exit

cont14:                                           ; preds = %i43
  store i64 %res, ptr %r14, align 8
  br label %i44

cont18:                                           ; preds = %i45
  br label %i46

cont22:                                           ; preds = %i46
  br label %i47

cont26:                                           ; preds = %i49
  br label %i50
}

; Function Attrs: minsize optsize
define private i64 @"$list_find.12"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i52

i52:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i53

i53:                                              ; preds = %i52
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i54

i54:                                              ; preds = %i53
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i55

i55:                                              ; preds = %cont16, %i54
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r7, align 8
  br label %i56

i56:                                              ; preds = %i55
  %r7.v = load i64, ptr %r7, align 8
  %isempty = call i64 @rt_is_empty(ptr %0, i64 %r7.v)
  store i64 %isempty, ptr %r6, align 8
  br label %i57

i57:                                              ; preds = %i56
  %r6.v = load i64, ptr %r6, align 8
  %jz = icmp eq i64 %r6.v, 0
  br i1 %jz, label %i60, label %i58

i58:                                              ; preds = %i57
  store i64 0, ptr %r5, align 8
  br label %i59

i59:                                              ; preds = %i58
  br label %i61

i60:                                              ; preds = %i57
  store i64 1, ptr %r5, align 8
  br label %i61

i61:                                              ; preds = %i60, %i59
  %r5.v = load i64, ptr %r5, align 8
  %jz1 = icmp eq i64 %r5.v, 0
  br i1 %jz1, label %i74, label %i62

i62:                                              ; preds = %i61
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r9, align 8
  br label %i63

i63:                                              ; preds = %i62
  %r2.v2 = load i64, ptr %r2, align 8
  store i64 %r2.v2, ptr %r11, align 8
  br label %i64

i64:                                              ; preds = %i63
  %r11.v = load i64, ptr %r11, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r11.v)
  store i64 %head, ptr %r10, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i65:                                              ; preds = %cont
  %r9.v = load i64, ptr %r9, align 8
  store i64 %r9.v, ptr %a0, align 8
  br label %i66

i66:                                              ; preds = %i65
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a1, align 8
  br label %i67

i67:                                              ; preds = %i66
  %guard3 = call i64 @rt_enter(ptr %0)
  %trip4 = icmp ne i64 %guard3, 0
  br i1 %trip4, label %exit, label %cont5

i68:                                              ; preds = %cont5
  %rr.v = load i64, ptr %rr, align 8
  store i64 %rr.v, ptr %r8, align 8
  br label %i69

i69:                                              ; preds = %i68
  %r8.v = load i64, ptr %r8, align 8
  %jz8 = icmp eq i64 %r8.v, 0
  br i1 %jz8, label %i72, label %i70

i70:                                              ; preds = %i69
  store i64 0, ptr %r4, align 8
  br label %i71

i71:                                              ; preds = %i70
  br label %i73

i72:                                              ; preds = %i69
  store i64 1, ptr %r4, align 8
  br label %i73

i73:                                              ; preds = %i72, %i71
  br label %i75

i74:                                              ; preds = %i61
  store i64 0, ptr %r4, align 8
  br label %i75

i75:                                              ; preds = %i74, %i73
  %r4.v = load i64, ptr %r4, align 8
  %jz9 = icmp eq i64 %r4.v, 0
  br i1 %jz9, label %i81, label %i76

i76:                                              ; preds = %i75
  %r2.v10 = load i64, ptr %r2, align 8
  store i64 %r2.v10, ptr %r14, align 8
  br label %i77

i77:                                              ; preds = %i76
  %r14.v = load i64, ptr %r14, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r14.v)
  store i64 %tail, ptr %r2, align 8
  %guard11 = call i64 @rt_faulted(ptr %0)
  %trip12 = icmp ne i64 %guard11, 0
  br i1 %trip12, label %exit, label %cont13

i78:                                              ; preds = %cont13
  store i64 0, ptr %r13, align 8
  br label %i79

i79:                                              ; preds = %i78
  store i64 0, ptr %r12, align 8
  br label %i80

i80:                                              ; preds = %i79
  %guard14 = call i64 @rt_tick(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i81:                                              ; preds = %i75
  store i64 0, ptr %r3, align 8
  br label %i82

i82:                                              ; preds = %i81
  %r2.v17 = load i64, ptr %r2, align 8
  store i64 %r2.v17, ptr %r15, align 8
  br label %i83

i83:                                              ; preds = %i82
  %r15.v = load i64, ptr %r15, align 8
  store i64 %r15.v, ptr %a0, align 8
  br label %i84

i84:                                              ; preds = %i83
  %guard18 = call i64 @rt_enter(ptr %0)
  %trip19 = icmp ne i64 %guard18, 0
  br i1 %trip19, label %exit, label %cont20

i85:                                              ; preds = %cont20
  %rr.v23 = load i64, ptr %rr, align 8
  ret i64 %rr.v23

exit:                                             ; preds = %i84, %i80, %i77, %i67, %i64
  ret i64 0

cont:                                             ; preds = %i64
  br label %i65

cont5:                                            ; preds = %i67
  %a0.v6 = load i64, ptr %a0, align 8
  %a1.v7 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.6"(ptr %0, i64 %a0.v6, i64 %a1.v7)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i68

cont13:                                           ; preds = %i77
  br label %i78

cont16:                                           ; preds = %i80
  br label %i55

cont20:                                           ; preds = %i84
  %a0.v21 = load i64, ptr %a0, align 8
  %call22 = call i64 @"$list_first.0"(ptr %0, i64 %a0.v21)
  store i64 %call22, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i85
}

; Function Attrs: minsize optsize
define private i64 @"$option_unwrap_or.22"(ptr %0, i64 %1, i64 %2) #1 {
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
  br label %i87

i87:                                              ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i88

i88:                                              ; preds = %i87
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i89

i89:                                              ; preds = %i88
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i90

i90:                                              ; preds = %i89
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r5, align 8
  br label %i91

i91:                                              ; preds = %i90
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i92:                                              ; preds = %cont
  store i64 1, ptr %r6, align 8
  br label %i93

i93:                                              ; preds = %i92
  %r4.v = load i64, ptr %r4, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r4.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i94

i94:                                              ; preds = %i93
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i100, label %i95

i95:                                              ; preds = %i94
  %r2.v1 = load i64, ptr %r2, align 8
  store i64 %r2.v1, ptr %r9, align 8
  br label %i96

i96:                                              ; preds = %i95
  %r9.v = load i64, ptr %r9, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i97:                                              ; preds = %cont4
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i98:                                              ; preds = %cont8
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %rr, align 8
  br label %i99

i99:                                              ; preds = %i98
  br label %i101

i100:                                             ; preds = %i94
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %rr, align 8
  br label %i101

i101:                                             ; preds = %i100, %i99
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i97, %i96, %i91
  ret i64 0

cont:                                             ; preds = %i91
  br label %i92

cont4:                                            ; preds = %i96
  br label %i97

cont8:                                            ; preds = %i97
  br label %i98
}

; Function Attrs: minsize optsize
define private i64 @"$option_and_then.26"(ptr %0, i64 %1, i64 %2) #1 {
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
  %rr = alloca i64, align 8
  store i64 0, ptr %rr, align 8
  br label %i103

i103:                                             ; preds = %prologue
  %a0.v = load i64, ptr %a0, align 8
  store i64 %a0.v, ptr %r0, align 8
  br label %i104

i104:                                             ; preds = %i103
  %a1.v = load i64, ptr %a1, align 8
  store i64 %a1.v, ptr %r1, align 8
  br label %i105

i105:                                             ; preds = %i104
  %r0.v = load i64, ptr %r0, align 8
  store i64 %r0.v, ptr %r2, align 8
  br label %i106

i106:                                             ; preds = %i105
  %r2.v = load i64, ptr %r2, align 8
  store i64 %r2.v, ptr %r5, align 8
  br label %i107

i107:                                             ; preds = %i106
  %r5.v = load i64, ptr %r5, align 8
  %head = call i64 @rt_head(ptr %0, i64 %r5.v)
  store i64 %head, ptr %r4, align 8
  %guard = call i64 @rt_faulted(ptr %0)
  %trip = icmp ne i64 %guard, 0
  br i1 %trip, label %exit, label %cont

i108:                                             ; preds = %cont
  store i64 1, ptr %r6, align 8
  br label %i109

i109:                                             ; preds = %i108
  %r4.v = load i64, ptr %r4, align 8
  %r6.v = load i64, ptr %r6, align 8
  %cmp = icmp eq i64 %r4.v, %r6.v
  %cmpw = zext i1 %cmp to i64
  store i64 %cmpw, ptr %r3, align 8
  br label %i110

i110:                                             ; preds = %i109
  %r3.v = load i64, ptr %r3, align 8
  %jz = icmp eq i64 %r3.v, 0
  br i1 %jz, label %i120, label %i111

i111:                                             ; preds = %i110
  %r2.v1 = load i64, ptr %r2, align 8
  store i64 %r2.v1, ptr %r9, align 8
  br label %i112

i112:                                             ; preds = %i111
  %r9.v = load i64, ptr %r9, align 8
  %tail = call i64 @rt_tail(ptr %0, i64 %r9.v)
  store i64 %tail, ptr %r8, align 8
  %guard2 = call i64 @rt_faulted(ptr %0)
  %trip3 = icmp ne i64 %guard2, 0
  br i1 %trip3, label %exit, label %cont4

i113:                                             ; preds = %cont4
  %r8.v = load i64, ptr %r8, align 8
  %head5 = call i64 @rt_head(ptr %0, i64 %r8.v)
  store i64 %head5, ptr %r7, align 8
  %guard6 = call i64 @rt_faulted(ptr %0)
  %trip7 = icmp ne i64 %guard6, 0
  br i1 %trip7, label %exit, label %cont8

i114:                                             ; preds = %cont8
  %r1.v = load i64, ptr %r1, align 8
  store i64 %r1.v, ptr %r10, align 8
  br label %i115

i115:                                             ; preds = %i114
  %r7.v = load i64, ptr %r7, align 8
  store i64 %r7.v, ptr %r11, align 8
  br label %i116

i116:                                             ; preds = %i115
  %r10.v = load i64, ptr %r10, align 8
  store i64 %r10.v, ptr %a0, align 8
  br label %i117

i117:                                             ; preds = %i116
  %r11.v = load i64, ptr %r11, align 8
  store i64 %r11.v, ptr %a1, align 8
  br label %i118

i118:                                             ; preds = %i117
  %guard9 = call i64 @rt_enter(ptr %0)
  %trip10 = icmp ne i64 %guard9, 0
  br i1 %trip10, label %exit, label %cont11

i119:                                             ; preds = %cont11
  br label %i123

i120:                                             ; preds = %i110
  store i64 0, ptr %r12, align 8
  br label %i121

i121:                                             ; preds = %i120
  store i64 0, ptr %r13, align 8
  br label %i122

i122:                                             ; preds = %i121
  %r12.v = load i64, ptr %r12, align 8
  %r13.v = load i64, ptr %r13, align 8
  %cons = call i64 @rt_cons(ptr %0, i64 %r12.v, i64 %r13.v)
  store i64 %cons, ptr %rr, align 8
  %guard14 = call i64 @rt_faulted(ptr %0)
  %trip15 = icmp ne i64 %guard14, 0
  br i1 %trip15, label %exit, label %cont16

i123:                                             ; preds = %cont16, %i119
  %rr.v = load i64, ptr %rr, align 8
  ret i64 %rr.v

exit:                                             ; preds = %i122, %i118, %i113, %i112, %i107
  ret i64 0

cont:                                             ; preds = %i107
  br label %i108

cont4:                                            ; preds = %i112
  br label %i113

cont8:                                            ; preds = %i113
  br label %i114

cont11:                                           ; preds = %i118
  %a0.v12 = load i64, ptr %a0, align 8
  %a1.v13 = load i64, ptr %a1, align 8
  %call = call i64 @"$apply1.6"(ptr %0, i64 %a0.v12, i64 %a1.v13)
  store i64 %call, ptr %rr, align 8
  call void @rt_leave(ptr %0)
  br label %i119

cont16:                                           ; preds = %i122
  br label %i123
}

attributes #0 = { nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none) }
attributes #1 = { minsize optsize }
