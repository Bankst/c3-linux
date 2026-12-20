// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * A simulated flash with the rules of the STM32F103: an erase sets a
 * 1 KiB page to 0xFF, a 16-bit word can only be written when it is
 * 0xFFFF, or with 0x0000 (else PGERR). The write range is the one of
 * flash.c.
 */
#include <string.h>

#include "../src/slots.h"
#include "flashsim.h"

uint8_t sim_flash[SIM_SIZE];
int sim_writes, sim_erases, sim_kicks;
int sim_ops_left = -1;
int sim_partial = 1;
static int cut_done;

void sim_reset(void)
{
	memset(sim_flash, 0xFF, sizeof(sim_flash));
	sim_writes = sim_erases = sim_kicks = 0;
	sim_ops_left = -1;
	cut_done = 0;
}

uint8_t *sim_at(uint32_t addr)
{
	return &sim_flash[addr - SIM_BASE];
}

/* 1: do the operation. 0: no power. -1: the power goes during it. */
static int power(void)
{
	if (sim_ops_left == 0) {
		if (cut_done || !sim_partial)
			return 0;
		cut_done = 1;
		return -1;
	}
	if (sim_ops_left > 0)
		sim_ops_left--;
	return 1;
}

const uint8_t *hw_flash_ptr(uint32_t addr)
{
	return sim_at(addr);
}

int hw_flash_erase(uint32_t addr)
{
	if (addr < WRITE_START || addr >= WRITE_END || addr % FLASH_PAGE)
		return 0;
	switch (power()) {
	case 0:
		return 0;
	case -1: {
		/* Erasing sets bits: some of them. Old values can then look
		 * like new ones (a higher seq, a cleared mark). */
		uint8_t *p = sim_at(addr);
		int i;

		for (i = 0; i < (int)FLASH_PAGE; i++)
			p[i] |= 0xA5;
		return 0;
	}
	}
	memset(sim_at(addr), 0xFF, FLASH_PAGE);
	sim_erases++;
	return 1;
}

int hw_flash_write16(uint32_t addr, uint16_t v)
{
	uint8_t *p;
	uint16_t old;

	if (addr < WRITE_START || addr >= WRITE_END || addr % 2)
		return 0;
	p = sim_at(addr);
	old = (uint16_t)(p[0] | p[1] << 8);
	switch (power()) {
	case 0:
		return 0;
	case -1:
		/* Programming only clears bits: some of them. */
		v = (uint16_t)(old & (v | 0x5A5A));
		p[0] = (uint8_t)v;
		p[1] = (uint8_t)(v >> 8);
		return 0;
	}
	if (old != 0xFFFF && v != 0)
		return 0; /* PGERR */
	p[0] = (uint8_t)v;
	p[1] = (uint8_t)(v >> 8);
	sim_writes++;
	return 1;
}

void hw_wdg_kick(void)
{
	sim_kicks++;
}
