ENTRY(reset)
SECTIONS {
 .text 0x08000000 : { KEEP(*(.vectors)) *(.text*) *(.rodata*) }
 .itcm 0x00002000 : { *(.itcm*) }
 .xip 0x90040000 : { *(.xip*) }
}
