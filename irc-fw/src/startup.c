// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * Vector table, app header and reset handler of the IR controller app.
 *
 * The stock loader starts the app at 0x08003800: it sets the stack from
 * word 0 and jumps to word 1. The app header follows the 59 vectors at
 * 0x080038EC, with the values of the stock image, because it is not
 * known what the loader reads from it.
 */
#include <stdint.h>

#include "stm32f103.h"

extern uint32_t _data_start, _data_end, _data_load, _bss_start, _bss_end;
extern uint32_t _stack_top;

int main(void);
void tim2_isr(void);
void tim4_isr(void);
void i2c1_ev_isr(void);
void i2c1_er_isr(void);
void systick_isr(void);

void reset_handler(void)
{
	uint32_t *src = &_data_load;
	uint32_t *dst;

	/* The loader may have left interrupts and peripherals on: start
	 * with all interrupts off, as after a reset. */
	irq_off();
	NVIC_ICER(0) = 0xFFFFFFFFu;
	NVIC_ICER(1) = 0xFFFFFFFFu;
	SYST_CSR = 0;
	SCB_VTOR = 0x08003800u;
	for (dst = &_data_start; dst < &_data_end;)
		*dst++ = *src++;
	for (dst = &_bss_start; dst < &_bss_end;)
		*dst++ = 0;
	main();
	for (;;)
		;
}

/* An interrupt with no handler: switch it off and go on. */
static void unused_isr(void)
{
	uint32_t ipsr;

	__asm__ volatile("mrs %0, ipsr" : "=r"(ipsr));
	if (ipsr >= 16)
		irq_disable((int)(ipsr - 16));
}

/* A fault: reset the IRC. It then starts again through the loader, and
 * the OUT can still restore the stock firmware. */
static void fault_isr(void)
{
	SCB_AIRCR = 0x05FA0004u; /* SYSRESETREQ */
	for (;;)
		;
}

#define IRQ(n) [16 + (n)]

__attribute__((section(".vectors"), used))
static void (*const vectors[59])(void) = {
	[0] = (void (*)(void))&_stack_top,
	[1] = reset_handler,
	[2] = fault_isr,        /* NMI */
	[3] = fault_isr,        /* hard fault */
	[4] = fault_isr,        /* memory management */
	[5] = fault_isr,        /* bus fault */
	[6] = fault_isr,        /* usage fault */
	[11] = unused_isr,      /* SVC */
	[12] = unused_isr,      /* debug monitor */
	[14] = unused_isr,      /* PendSV */
	[15] = systick_isr,
	IRQ(0) = unused_isr, IRQ(1) = unused_isr, IRQ(2) = unused_isr,
	IRQ(3) = unused_isr, IRQ(4) = unused_isr, IRQ(5) = unused_isr,
	IRQ(6) = unused_isr, IRQ(7) = unused_isr, IRQ(8) = unused_isr,
	IRQ(9) = unused_isr, IRQ(10) = unused_isr, IRQ(11) = unused_isr,
	IRQ(12) = unused_isr, IRQ(13) = unused_isr, IRQ(14) = unused_isr,
	IRQ(15) = unused_isr, IRQ(16) = unused_isr, IRQ(17) = unused_isr,
	IRQ(18) = unused_isr, IRQ(19) = unused_isr, IRQ(20) = unused_isr,
	IRQ(21) = unused_isr, IRQ(22) = unused_isr, IRQ(23) = unused_isr,
	IRQ(24) = unused_isr, IRQ(25) = unused_isr, IRQ(26) = unused_isr,
	IRQ(27) = unused_isr,
	IRQ(IRQ_TIM2) = tim2_isr,
	IRQ(IRQ_TIM3) = unused_isr,
	IRQ(IRQ_TIM4) = tim4_isr,
	IRQ(IRQ_I2C1_EV) = i2c1_ev_isr,
	IRQ(IRQ_I2C1_ER) = i2c1_er_isr,
	IRQ(33) = unused_isr, IRQ(34) = unused_isr, IRQ(35) = unused_isr,
	IRQ(36) = unused_isr, IRQ(37) = unused_isr, IRQ(38) = unused_isr,
	IRQ(39) = unused_isr, IRQ(40) = unused_isr, IRQ(41) = unused_isr,
	IRQ(42) = unused_isr,
};

/* The app header (36 bytes) with the stock values: the version 1.2456.42
 * and the word 0x80C9 (0xC9 is the card ID in the upload header of the
 * OUT). The first three words are addresses in the stock image. */
struct app_header {
	uint32_t code_end;
	uint32_t code_start;
	uint32_t word2;
	char prefix[4];
	uint8_t zero[8];
	uint16_t major, minor, build;
	uint16_t id;
	uint32_t zero2;
};

__attribute__((section(".app_header"), used))
static const struct app_header header = {
	0x0800F3E8u, 0x08003910u, 0x0800D0FFu, "IRC", { 0 },
	1, 2456, 42, 0x80C9u, 0,
};
