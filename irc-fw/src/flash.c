// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * Flash erase and write for the slots (RM0008 section 3.3.3). The HSI
 * must be on. The CPU stops while the flash is busy, because the code
 * runs from flash: about 20-40 ms for a page erase, 50 us for a word.
 *
 * Only WRITE_START to WRITE_END can be changed: never the loader, the
 * start stage or the settings page.
 */
#include "slots.h"
#include "stm32f103.h"

#define FLASH_KEYR    REG(0x40022004u)
#define FLASH_SR      REG(0x4002200Cu)
#define FLASH_CR      REG(0x40022010u)
#define FLASH_AR      REG(0x40022014u)
#define SR_BSY        (1u << 0)
#define SR_PGERR      (1u << 2)
#define SR_WRPRTERR   (1u << 4)
#define SR_EOP        (1u << 5)
#define CR_PG         (1u << 0)
#define CR_PER        (1u << 1)
#define CR_STRT       (1u << 6)
#define CR_LOCK       (1u << 7)

const uint8_t *hw_flash_ptr(uint32_t addr)
{
	return (const uint8_t *)addr;
}

static void unlock(void)
{
	RCC_CR |= RCC_CR_HSION;
	while (!(RCC_CR & RCC_CR_HSIRDY))
		;
	if (FLASH_CR & CR_LOCK) {
		FLASH_KEYR = 0x45670123u;
		FLASH_KEYR = 0xCDEF89ABu;
	}
}

/* Waits for the end, clears the flags. 1 if no error. */
static int done(void)
{
	uint32_t sr;

	while (FLASH_SR & SR_BSY)
		;
	sr = FLASH_SR;
	FLASH_SR = SR_PGERR | SR_WRPRTERR | SR_EOP;
	return !(sr & (SR_PGERR | SR_WRPRTERR));
}

int hw_flash_erase(uint32_t addr)
{
	const volatile uint32_t *p = (const volatile uint32_t *)addr;
	int ok, i;

	if (addr < WRITE_START || addr >= WRITE_END || addr % FLASH_PAGE)
		return 0;
	unlock();
	done();
	FLASH_CR = CR_PER;
	FLASH_AR = addr;
	FLASH_CR = CR_PER | CR_STRT;
	ok = done();
	FLASH_CR = CR_LOCK;
	for (i = 0; ok && i < (int)(FLASH_PAGE / 4); i++)
		ok = p[i] == 0xFFFFFFFFu;
	return ok;
}

int hw_flash_write16(uint32_t addr, uint16_t v)
{
	volatile uint16_t *p = (volatile uint16_t *)addr;
	int ok;

	if (addr < WRITE_START || addr >= WRITE_END || addr % 2)
		return 0;
	unlock();
	done();
	FLASH_CR = CR_PG;
	*p = v;
	ok = done();
	FLASH_CR = CR_LOCK;
	return ok && *p == v;
}
