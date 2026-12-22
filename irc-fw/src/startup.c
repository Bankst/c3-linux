// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * Vector table, image header and reset handler of the IR controller app.
 *
 * The app runs from slot A or slot B (layout.h). The start stage sets the
 * stack from word 0 of the slot and jumps to word 1. The image header
 * follows the 59 vectors. The Makefile fills in its length and CRC.
 */
#include <stdint.h>

#include "slots.h"
#include "stm32f103.h"

extern uint32_t _data_start, _data_end, _data_load, _bss_start, _bss_end;
extern uint32_t _stack_top;

int main(void);
void tim2_isr(void);
void tim4_isr(void);
void i2c1_ev_isr(void);
void i2c1_er_isr(void);
void systick_isr(void);

static void (*const vectors[59])(void);

void reset_handler(void)
{
	uint32_t *src = &_data_load;
	uint32_t *dst;

	/* The loader may have left interrupts and peripherals on: start
	 * with all interrupts off, as after a reset. */
	irq_off();
	basepri_clear();
	NVIC_ICER(0) = 0xFFFFFFFFu;
	NVIC_ICER(1) = 0xFFFFFFFFu;
	SYST_CSR = 0;
	SCB_VTOR = (uint32_t)vectors;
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

/* A fault: reset the IRC. It starts again through the loader and the
 * stage. A new image that faults uses one of its tries (slots.h). */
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

/* The image header. mkimage.py fills in len and crc. */
__attribute__((section(".img_header"), used))
static const struct img_header header = {
	IMG_MAGIC, SLOT_BASE, 0, 0, "irc " FW_VERSION,
};
