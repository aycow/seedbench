/* SPDX-License-Identifier: Apache-2.0
 * Virtual Seed. The DTCM stack is outside the DMA-accessible D2 region. */
ENTRY(Reset_Handler)
MEMORY {
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 128K
    D2    (rw)  : ORIGIN = 0x30000000, LENGTH = 288K
    SDRAM (rw)  : ORIGIN = 0xc0000000, LENGTH = 64M
}
SECTIONS {
    .isr_vector : { KEEP(*(.isr_vector)) } > FLASH
    .text : { *(.text*) *(.rodata*) . = ALIGN(4); } > FLASH
    .data : { *(.data*) *(.init_array*) *(.fini_array*) } > D2
    ASSERT(SIZEOF(.data) == 0, "No initialized data or global constructors allowed")
    .bss (NOLOAD) : {
        . = ALIGN(4);
        __clear_start = .;
        *(.bss*) *(COMMON)
        . = ALIGN(4);
        __clear_end = .;
    } > D2
    .delay (NOLOAD) : { *(.delay) } > SDRAM
    /DISCARD/ : { *(.comment) *(.note*) }
}
