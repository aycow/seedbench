/* SPDX-License-Identifier: Apache-2.0
 * Independent reset and interrupt entry for the virtual board only. */
.syntax unified
.thumb
.section .isr_vector, "a"
.word 0x20020000, Reset_Handler
.rept 14
.word Trap
.endr
.rept 12
.word Trap
.endr
.word DMA1_Stream1_IRQHandler
.rept 137
.word Trap
.endr

.text
.thumb_func
.global Reset_Handler
Reset_Handler:
    ldr r0, =0xe000ed88
    ldr r1, =0x00f00000
    str r1, [r0]
    dsb
    isb
    ldr r0, =__clear_start
    ldr r1, =__clear_end
    movs r2, #0
clear:
    cmp r0, r1
    bhs ready
    str r2, [r0], #4
    b clear
ready:
    bl main
.size Reset_Handler, .-Reset_Handler

.thumb_func
Trap:
    b Trap
.size Trap, .-Trap

