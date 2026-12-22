/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The start stage: 2 KiB at 0x08003800, where the stock loader starts the
 * app. The app header stays at 0x080038EC. The last 2 bytes hold the
 * loader CRC (mkimage.py swd).
 */
MEMORY
{
	FLASH (rx) : ORIGIN = 0x08003800, LENGTH = 0x800
	/* Not 0x20000000-0x2000000F: the mode word of the stock loader. */
	RAM (rwx)  : ORIGIN = 0x20000010, LENGTH = 20K - 16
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
	ASSERT(_data_load + SIZEOF(.data) <= ORIGIN(FLASH) + LENGTH(FLASH) - 2,
	       "the last 2 bytes of the stage are for the loader CRC")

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
