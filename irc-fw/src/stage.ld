/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The start stage: 2 KiB at 0x08003800, where the stock loader starts the
 * app. The stock app header stays at 0x080038EC.
 */
MEMORY
{
	FLASH (rx) : ORIGIN = 0x08003800, LENGTH = 0x800
	RAM (rwx)  : ORIGIN = 0x20000000, LENGTH = 20K
}

ENTRY(stage_reset)

SECTIONS
{
	.text :
	{
		KEEP(*(.vectors))
		ASSERT(. == ORIGIN(FLASH) + 0xEC, "the vector table must be 59 entries");
		KEEP(*(.app_header))
		ASSERT(. == ORIGIN(FLASH) + 0x110, "the app header must be 36 bytes");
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
}
