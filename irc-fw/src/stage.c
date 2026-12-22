// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * The start stage at 0x08003800, where the stock loader starts the app:
 * it sets the stack from word 0 and jumps to word 1, with VTOR still on
 * the loader and BASEPRI 0xF0. The stage picks a
 * slot (slots.h) and starts the app in it. With no bootable slot it
 * enters the stock loader, as IRPROG does, so the OUT can still upload
 * the stock image.
 *
 * The stage is written only by SWD. Keep it small and simple.
 */
#include <stdint.h>

#include "slots.h"
#include "stm32f103.h"

extern uint32_t _data_start, _data_end, _data_load, _bss_start, _bss_end;
extern uint32_t _stack_top;

void hw_wdg_kick(void)
{
}

static void enter_loader(void)
{
	volatile uint8_t *ram = (volatile uint8_t *)RAM_BASE;
	volatile uint32_t n;

	/* As the stock app: "UPG\0" and 0xF0 at the start of RAM, then a
	 * reset through the window watchdog. */
	ram[0] = 'U';
	ram[1] = 'P';
	ram[2] = 'G';
	ram[3] = 0;
	ram[4] = 0xF0;
	RCC_APB1ENR |= RCC_APB1_WWDG;
	WWDG_CR = 0xCF;
	for (n = 0; n < 2000000u; n++)
		;
	SCB_AIRCR = 0x05FA0004u;
	for (;;)
		;
}

void stage_reset(void)
{
	uint32_t *src = &_data_load;
	uint32_t *dst;
	uint32_t base, sp, pc;
	int slot;

	irq_off();
	basepri_clear();
	SCB_VTOR = STAGE_BASE;
	NVIC_ICER(0) = 0xFFFFFFFFu;
	NVIC_ICER(1) = 0xFFFFFFFFu;
	SYST_CSR = 0;
	for (dst = &_data_start; dst < &_data_end;)
		*dst++ = *src++;
	for (dst = &_bss_start; dst < &_bss_end;)
		*dst++ = 0;

	slot = slot_choose();
	if (slot < 0)
		enter_loader();
	base = slot_base(slot);
	sp = *(const volatile uint32_t *)base;
	pc = *(const volatile uint32_t *)(base + 4);
	SCB_VTOR = base;
	/* Interrupts stay off: the app turns them on. */
	__asm__ volatile("msr msp, %0\n\tbx %1" : : "r"(sp), "r"(pc) : "memory");
	for (;;)
		;
}

static void stage_fault(void)
{
	SCB_AIRCR = 0x05FA0004u;
	for (;;)
		;
}

__attribute__((section(".vectors"), used))
static void (*const vectors[59])(void) = {
	[0] = (void (*)(void))&_stack_top,
	[1] = stage_reset,
	[2] = stage_fault, [3] = stage_fault, [4] = stage_fault,
	[5] = stage_fault, [6] = stage_fault,
};

/* The app header at 0x080038EC, as in the stock image. Before the stock
 * loader starts the app, it checks that the prefix starts with "IR" and
 * that the CRC-16/XMODEM of crc_start..crc_end (inclusive) is the 16-bit
 * word at crc_addr. Here the range is the stage, and mkimage.py swd
 * writes the CRC into the last 2 bytes of the stage. The loader reads
 * the card ID (0xC9, low byte of id) only in an upload. */
struct app_header {
	uint32_t crc_addr;
	uint32_t crc_start;
	uint32_t crc_end;
	char prefix[4];
	uint8_t zero[8];
	uint16_t major, minor, build;
	uint16_t id;
	uint32_t zero2;
};

__attribute__((section(".app_header"), used))
static const struct app_header header = {
	STAGE_BASE + STAGE_CRC_OFF, STAGE_BASE, STAGE_BASE + STAGE_CRC_OFF - 1,
	"IRC", { 0 },
	1, 2456, 42, 0x80C9u, 0,
};
