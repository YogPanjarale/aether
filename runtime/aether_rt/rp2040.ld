/* The memory layout of an Aether program on the RP2040 (Shrike-Lite).
 *
 * The compiler links with this script (see `aether_llvm/src/link.rs`).
 * Flash starts at 0x10000000: the 256-byte second-stage boot loader, then
 * the vector table at 0x10000100, where the boot loader looks for it, then
 * code and constants. RAM is the 256 KB of striped SRAM; the stack starts
 * at its top and grows down. */

ENTRY(aether_reset)
EXTERN(AETHER_BOOT2 AETHER_VECTORS)

MEMORY {
    BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100
    FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100
    RAM   : ORIGIN = 0x20000000, LENGTH = 256K
}

_stack_top = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS {
    .boot2 ORIGIN(BOOT2) : {
        KEEP(*(.boot2));
    } > BOOT2

    .vector_table ORIGIN(FLASH) : {
        LONG(_stack_top);
        KEEP(*(.vector_table.exceptions));
    } > FLASH

    .text : {
        *(.text .text.*);
    } > FLASH

    .rodata : ALIGN(4) {
        *(.rodata .rodata.*);
        . = ALIGN(4);
    } > FLASH

    .data : ALIGN(4) {
        __sdata = .;
        *(.data .data.*);
        . = ALIGN(4);
        __edata = .;
    } > RAM AT > FLASH
    __sidata = LOADADDR(.data);

    .bss (NOLOAD) : ALIGN(4) {
        __sbss = .;
        *(.bss .bss.* COMMON);
        . = ALIGN(4);
        __ebss = .;
    } > RAM

    /DISCARD/ : {
        *(.ARM.exidx .ARM.exidx.*);
    }
}
