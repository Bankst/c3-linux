/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The app in one slot (layout.h). The Makefile runs it through the C
 * preprocessor with SLOT_BASE = 0x08004000 (slot A) or 0x08010000
 * (slot B). The last page of the slot is its state page: not here.
 */
MEMORY
{
	FLASH (rx) : ORIGIN = SLOT_BASE, LENGTH = 0xBC00
	/* Not 0x20000000-0x2000000F: the mode word of the stock loader. */
	RAM (rwx)  : ORIGIN = 0x20000010, LENGTH = 20K - 16
}

ENTRY(reset_handler)

SECTIONS
{
	.text :
	{
		KEEP(*(.vectors))
		/* The image header follows the 59 vectors. */
		ASSERT(. == ORIGIN(FLASH) + 0xEC, "the vector table must be 59 entries");
		KEEP(*(.img_header))
		ASSERT(. == ORIGIN(FLASH) + 0x10C, "the image header must be 32 bytes");
		*(.text*)
		*(.rodata*)
		. = ALIGN(4);
	} > FLASH

	.data :
	{
		_data_start = .;
		*(.data*)
		. = ALIGN(4);
		_data_end = .;
	} > RAM AT > FLASH
	_data_load = LOADADDR(.data);

	.bss (NOLOAD) :
	{
		_bss_start = .;
		*(.bss*)
		*(COMMON)
		. = ALIGN(4);
		_bss_end = .;
	} > RAM

	_stack_top = ORIGIN(RAM) + LENGTH(RAM);
	ASSERT(_bss_end + 2K <= _stack_top, "less than 2 KiB of stack")
}
