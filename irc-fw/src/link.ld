/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The app of the IR controller. The stock loader is in 0x08000000 to
 * 0x080037FF and must stay. The last flash page (0x0801FC00) is the
 * settings page of the stock firmware: keep it free.
 */
MEMORY
{
	FLASH (rx) : ORIGIN = 0x08003800, LENGTH = 0x1C400
	RAM (rwx)  : ORIGIN = 0x20000000, LENGTH = 20K
}

ENTRY(reset_handler)

SECTIONS
{
	.text :
	{
		KEEP(*(.vectors))
		/* The app header follows the 59 vectors, as in the stock image. */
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
	ASSERT(_bss_end + 2K <= _stack_top, "less than 2 KiB of stack")
}
