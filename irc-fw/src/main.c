// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * The hardware side of the IR controller app (STM32F103, 8 MHz crystal):
 * clocks, pins, the I2C slave to the OUT MCU, IR transmit and IR receive.
 * The logic is in the portable files (link, proto, irtx, irkeys,
 * irdecode).
 *
 * Pins (from the stock firmware):
 *   PA1  gate (mark/space envelope of the IR output), driven as a GPIO
 *   PA2  carrier bypass: low for modulated codes, high for baseband
 *   PA3  attention line to the OUT: idle high, short low pulse
 *   PA4  open-drain low, as the stock firmware (function not known)
 *   PA6  TIM3_CH1: carrier, also the time base of the gate timer
 *   PB5  status LED (open drain), toggles every 500 ms
 *   PB6/PB7  I2C1 slave, address 0x5A on the wire (7-bit 0x2D)
 *   PB8  TIM4_CH3: IR receiver (active low)
 *   PB10-PB14  IR port enables, active high (port 0 = PB10)
 *
 * The app runs from slot A or B (slots.h). A new image that is not
 * confirmed yet runs with the window watchdog: a hang resets the IRC and
 * uses one of its tries.
 *
 * The gate timer TIM2 counts the update events of TIM3 (internal trigger
 * ITR2), so one TIM2 count is one carrier or time base cycle. The stock
 * firmware counts the carrier on pin PA0 instead, which needs a wire
 * from PA6 on the board. PA0 stays an input here.
 */
#include <stddef.h>
#include <stdint.h>

#include "irkeys.h"
#include "irtx.h"
#include "link.h"
#include "proto.h"
#include "slots.h"
#include "stm32f103.h"

#define RX_MAX 256          /* times in one received frame */
#define RX_GAP_US 5500      /* a space this long ends a frame */
#define RX_MARK_US 12000    /* so does a mark: longer than the 9 ms of NEC */
#define ATTENTION_REPEAT_MS 200
/* A new image with no packet from the OUT in this time resets, and so
 * uses one of its tries. It must be shorter than the 2 s that the OUT
 * waits at its start, and c3hwd asks for the status at once after an
 * update. */
#define TRIAL_MS 1000

static uint32_t sysclk = 8000000;   /* updated by clock_init */
static volatile uint32_t ms;

static struct proto pr;

/* ---- helpers ---- */

static void pin_mode(uint32_t gpio, int pin, uint32_t mode)
{
	volatile uint32_t *cr = pin < 8 ? &GPIO_CRL(gpio) : &GPIO_CRH(gpio);
	int shift = (pin % 8) * 4;

	*cr = (*cr & ~(0xFu << shift)) | (mode << shift);
}

static void pin_set(uint32_t gpio, int pin, int high)
{
	if (high)
		GPIO_BSRR(gpio) = 1u << pin;
	else
		GPIO_BRR(gpio) = 1u << pin;
}

static void delay_us(uint32_t us)
{
	/* About 4 cycles per loop. */
	volatile uint32_t n = us * (sysclk / 4000000u);

	while (n--)
		;
}

void systick_isr(void)
{
	ms++;
}

/* ---- clocks ---- */

static void clock_init(void)
{
	uint32_t i;

	/* The loader may have left the PLL on. The PLL settings can only be
	 * written while it is off: go back to HSI first. */
	RCC_CR |= RCC_CR_HSION;
	RCC_CFGR &= ~3u;                       /* SYSCLK = HSI */
	while ((RCC_CFGR >> 2) & 3u)
		;
	RCC_CR &= ~RCC_CR_PLLON;
	while (RCC_CR & RCC_CR_PLLRDY)
		;
	RCC_CIR = 0x009F0000u;                 /* clear the ready flags */
	/* Peripherals to their reset state, then only ours on. */
	RCC_APB1RSTR = 0xFFFFFFFFu;
	RCC_APB1RSTR = 0;
	RCC_APB2RSTR = 0xFFFFFFFFu;
	RCC_APB2RSTR = 0;
	RCC_APB1ENR = 0;
	RCC_APB2ENR = 0;

	/* 8 MHz crystal x 9 = 72 MHz, APB1 = 36 MHz, flash 2 wait states. */
	RCC_CR |= RCC_CR_HSEON;
	for (i = 0; i < 200000 && !(RCC_CR & RCC_CR_HSERDY); i++)
		;
	FLASH_ACR = 0x12; /* 2 wait states, prefetch on */
	if (RCC_CR & RCC_CR_HSERDY) {
		RCC_CFGR = (1u << 16) | (7u << 18) | (4u << 8);
		sysclk = 72000000;
	} else {
		/* No crystal: HSI / 2 x 16 = 64 MHz. */
		RCC_CFGR = (14u << 18) | (4u << 8);
		sysclk = 64000000;
	}
	RCC_CR |= RCC_CR_PLLON;
	while (!(RCC_CR & RCC_CR_PLLRDY))
		;
	RCC_CFGR |= 2u; /* SYSCLK = PLL */
	while (((RCC_CFGR >> 2) & 3u) != 2u)
		;
	SYST_RVR = sysclk / 1000u - 1;
	SYST_CVR = 0;
	SYST_CSR = 7; /* HCLK, interrupt, enable */
}

/* APB1 runs at sysclk / 2, so its timers run at sysclk. */
static uint32_t timer_clock(void) { return sysclk; }

/* ---- pins ---- */

static const uint8_t port_pins[5] = { 10, 12, 14, 11, 13 };

static void ports_off(void)
{
	int i;

	for (i = 0; i < 5; i++)
		pin_set(GPIOB_BASE, port_pins[i], 0);
}

static void gpio_init(void)
{
	int i;

	RCC_APB2ENR |= RCC_APB2_AFIO | RCC_APB2_IOPA | RCC_APB2_IOPB |
		       RCC_APB2_IOPC;
	RCC_APB1ENR |= RCC_APB1_TIM2 | RCC_APB1_TIM3 | RCC_APB1_TIM4;
	pin_mode(GPIOA_BASE, 0, PIN_IN_FLOAT);
	pin_set(GPIOA_BASE, 1, 0);
	pin_mode(GPIOA_BASE, 1, PIN_OUT_PP_50);
	pin_set(GPIOA_BASE, 2, 0);
	pin_mode(GPIOA_BASE, 2, PIN_OUT_PP_50);
	pin_set(GPIOA_BASE, 3, 1);
	pin_mode(GPIOA_BASE, 3, PIN_OUT_PP_50);
	pin_set(GPIOA_BASE, 4, 0);
	pin_mode(GPIOA_BASE, 4, PIN_OUT_OD_50);
	pin_mode(GPIOA_BASE, 6, PIN_AF_PP_50);
	pin_set(GPIOB_BASE, 5, 0);
	pin_mode(GPIOB_BASE, 5, PIN_OUT_OD_50);
	pin_mode(GPIOB_BASE, 8, PIN_IN_FLOAT);
	for (i = 0; i < 5; i++) {
		pin_set(GPIOB_BASE, port_pins[i], 0);
		pin_mode(GPIOB_BASE, port_pins[i], PIN_OUT_PP_2);
	}
}

static void attention_pulse(void)
{
	pin_set(GPIOA_BASE, 3, 0);
	delay_us(50);
	pin_set(GPIOA_BASE, 3, 1);
}

/* ---- I2C1 slave ---- */

static volatile uint8_t i2c_reading, i2c_writing;

static void i2c_init(void)
{
	uint32_t pclk1_mhz = sysclk / 2000000u;

	pin_set(GPIOB_BASE, 6, 1);
	pin_set(GPIOB_BASE, 7, 1);
	pin_mode(GPIOB_BASE, 6, PIN_AF_OD_50);
	pin_mode(GPIOB_BASE, 7, PIN_AF_OD_50);
	RCC_APB1ENR |= RCC_APB1_I2C1;
	I2C_CR1 = I2C_CR1_SWRST;
	I2C_CR1 = 0;
	I2C_CR2 = pclk1_mhz;
	I2C_OAR1 = 0x4000u | 0x5Au;   /* 7-bit address 0x2D */
	I2C_CR1 = I2C_CR1_PE;
	I2C_CR1 = I2C_CR1_PE | I2C_CR1_ACK;
	I2C_CR2 = pclk1_mhz | I2C_CR2_ITEVTEN | I2C_CR2_ITBUFEN |
		  I2C_CR2_ITERREN;
	irq_priority(IRQ_I2C1_EV, 0x40);
	irq_priority(IRQ_I2C1_ER, 0x40);
	irq_enable(IRQ_I2C1_EV);
	irq_enable(IRQ_I2C1_ER);
}

void i2c1_ev_isr(void)
{
	uint32_t sr1 = I2C_SR1;

	if (sr1 & I2C_SR1_ADDR) {
		uint32_t sr2 = I2C_SR2; /* reading SR2 clears ADDR */

		if (sr2 & I2C_SR2_TRA) {
			i2c_reading = 1;
			i2c_writing = 0;
			I2C_DR = link_i2c_read_byte();
		} else {
			i2c_reading = 0;
			i2c_writing = 1;
			link_i2c_write_start();
		}
	}
	if (sr1 & I2C_SR1_RXNE)
		link_i2c_write_byte((uint8_t)I2C_DR);
	if ((sr1 & I2C_SR1_TXE) && !(sr1 & I2C_SR1_ADDR) && i2c_reading)
		I2C_DR = link_i2c_read_byte();
	if (sr1 & I2C_SR1_STOPF) {
		I2C_CR1 |= I2C_CR1_PE; /* clears STOPF after the SR1 read */
		if (i2c_writing)
			link_i2c_write_end();
		i2c_writing = 0;
	}
}

void i2c1_er_isr(void)
{
	uint32_t sr1 = I2C_SR1;

	if (sr1 & (I2C_SR1_AF | I2C_SR1_BERR)) {
		/* The master ended its read (NACK), or a bus error. A byte
		 * loaded into DR but not sent is still there when TXE is
		 * clear. */
		I2C_SR1 = ~(I2C_SR1_AF | I2C_SR1_BERR);
		if (i2c_reading) {
			link_i2c_read_end((sr1 & I2C_SR1_TXE) ? 0 : 1);
			i2c_reading = 0;
		}
		i2c_writing = 0;
	}
	if (sr1 & (I2C_SR1_ARLO | I2C_SR1_OVR))
		I2C_SR1 = ~(I2C_SR1_ARLO | I2C_SR1_OVR);
}

/* ---- IR transmit ---- */

static struct irtx_seq *tx_seq;
static volatile uint8_t tx_busy;
static uint8_t tx_mark_low;
static uint8_t tx_step;     /* bit 0: 0 in a mark, 1 in a space */
static uint8_t tx_ending;
static uint16_t tx_min;     /* shortest step in time base cycles */

/* The shortest step: 4 us. Shorter steps would starve the CPU and the
 * I2C bus (1-way serial at 230400 baud has 4.5 us bits). */
#define TX_MIN_STEP_US 4

static void gate(int mark)
{
	pin_set(GPIOA_BASE, 1, mark ? !tx_mark_low : tx_mark_low);
}

static uint16_t arr_of(uint16_t d)
{
	if (d < tx_min)
		d = tx_min;
	return d > 1 ? (uint16_t)(d - 1) : 1;
}

static void tx_stop(void)
{
	TIM_CR1(TIM2_BASE) = 0;
	TIM_DIER(TIM2_BASE) = 0;
	TIM_CR1(TIM3_BASE) = 0;
	TIM_CCER(TIM3_BASE) = 0;
	gate(0);
	ports_off();
	pin_set(GPIOA_BASE, 2, 0);
	tx_busy = 0;
}

int hw_tx_busy(void)
{
	return tx_busy;
}

void hw_tx_start(struct irtx_seq *seq, const struct irtx_code *c,
		 int mark_low)
{
	uint32_t n = (timer_clock() / 2 + c->base_hz / 2) / c->base_hz;
	uint16_t first = irtx_seq_next(seq);
	uint16_t second;

	if (!first || n < 2 || n > 0x10000)
		return;
	second = irtx_seq_next(seq);
	tx_min = (uint16_t)((c->base_hz * TX_MIN_STEP_US + 999999u) / 1000000u);
	tx_seq = seq;
	tx_mark_low = (uint8_t)mark_low;
	tx_step = 0;
	tx_ending = second == 0;
	tx_busy = 1;

	RCC_APB1RSTR |= RCC_APB1_TIM2 | RCC_APB1_TIM3;
	RCC_APB1RSTR &= ~(RCC_APB1_TIM2 | RCC_APB1_TIM3);

	/* TIM3: carrier PWM 50 % on PA6, TRGO on update. */
	TIM_PSC(TIM3_BASE) = 1;
	TIM_ARR(TIM3_BASE) = n - 1;
	TIM_CCR1(TIM3_BASE) = n / 2;
	TIM_CCMR1(TIM3_BASE) = (6u << 4) | (1u << 3); /* PWM 1, preload */
	TIM_CR2(TIM3_BASE) = 2u << 4;                /* MMS = update */
	TIM_CR1(TIM3_BASE) = TIM_CR1_ARPE;
	TIM_EGR(TIM3_BASE) = TIM_EGR_UG;
	TIM_SR(TIM3_BASE) = 0;
	TIM_CCER(TIM3_BASE) = c->modulated ? (TIM_CCER_CC1E | TIM_CCER_CC1P) : 0;

	/* TIM2: counts TIM3 updates. One period per step. */
	TIM_SMCR(TIM2_BASE) = (2u << 4) | 7u;        /* TS = ITR2, SMS = 7 */
	TIM_PSC(TIM2_BASE) = 0;
	TIM_CR1(TIM2_BASE) = TIM_CR1_URS;
	TIM_ARR(TIM2_BASE) = arr_of(first);
	TIM_EGR(TIM2_BASE) = TIM_EGR_UG;
	TIM_SR(TIM2_BASE) = 0;
	TIM_CR1(TIM2_BASE) = TIM_CR1_URS | TIM_CR1_ARPE;
	if (second)
		TIM_ARR(TIM2_BASE) = arr_of(second);  /* preload */
	TIM_DIER(TIM2_BASE) = TIM_DIER_UIE;

	pin_set(GPIOA_BASE, 2, !c->modulated);
	if (c->port < 5)
		pin_set(GPIOB_BASE, port_pins[c->port], 1);
	gate(1);
	/* The gate is set in this interrupt: it must never wait. */
	irq_priority(IRQ_TIM2, 0x00);
	irq_enable(IRQ_TIM2);
	TIM_CR1(TIM2_BASE) |= TIM_CR1_CEN;
	TIM_CR1(TIM3_BASE) |= TIM_CR1_CEN;
}

/* The end of a step: the next one starts. */
void tim2_isr(void)
{
	uint16_t d;

	TIM_SR(TIM2_BASE) = ~TIM_SR_UIF;
	if (tx_ending) {
		tx_stop();
		return;
	}
	tx_step ^= 1;
	gate(tx_step == 0);
	/* The step after this one goes into the ARR preload. */
	d = irtx_seq_next(tx_seq);
	if (d)
		TIM_ARR(TIM2_BASE) = arr_of(d);
	else
		tx_ending = 1;
}

/* ---- IR receive ---- */

static uint16_t rx_buf[2][RX_MAX];
static volatile uint16_t rx_ready_n;     /* times in the ready buffer */
static volatile uint8_t rx_ready;
static volatile uint8_t rx_fill;         /* buffer being filled */
static uint16_t rx_n, rx_last;
static uint8_t rx_active, rx_in_mark;

static void rx_init(void)
{
	TIM_PSC(TIM4_BASE) = timer_clock() / 1000000u - 1; /* 1 us */
	TIM_ARR(TIM4_BASE) = 0xFFFF;
	TIM_CCMR2(TIM4_BASE) = 1u;               /* CC3 input on TI3 */
	TIM_CCMR1(TIM4_BASE) = 0;                /* CC1: timeout compare */
	TIM_CCER(TIM4_BASE) = TIM_CCER_CC3E | TIM_CCER_CC3P; /* falling */
	TIM_EGR(TIM4_BASE) = TIM_EGR_UG;
	TIM_SR(TIM4_BASE) = 0;
	TIM_DIER(TIM4_BASE) = TIM_DIER_CC3IE;
	TIM_CR1(TIM4_BASE) = TIM_CR1_CEN;
	irq_priority(IRQ_TIM4, 0x80);
	irq_enable(IRQ_TIM4);
}

/* The time with no edge that ends the frame, in the present mark or space. */
static uint16_t rx_limit(void)
{
	return rx_in_mark ? RX_MARK_US : RX_GAP_US;
}

static void rx_end(void)
{
	/* A frame ends in a space (the receiver is idle again). */
	if (!rx_in_mark && rx_n > 0 && !rx_ready) {
		rx_ready_n = rx_n;
		rx_ready = 1;
		rx_fill ^= 1;
	}
	rx_active = 0;
	rx_in_mark = 0;
	TIM_DIER(TIM4_BASE) &= ~TIM_DIER_CC1IE;
	TIM_CCER(TIM4_BASE) |= TIM_CCER_CC3P;    /* wait for a falling edge */
}

void tim4_isr(void)
{
	uint32_t sr = TIM_SR(TIM4_BASE);

	if (sr & TIM_SR_CC3IF) {
		uint16_t t = (uint16_t)TIM_CCR3(TIM4_BASE); /* clears CC3IF */

		TIM_SR(TIM4_BASE) = ~TIM_SR_CC3OF;
		/* The timeout and this edge came together: end the old frame
		 * first. */
		if (rx_active && (uint16_t)(t - rx_last) > rx_limit())
			rx_end();
		if (!rx_active) {
			rx_active = 1;
			rx_n = 0;
		} else if (rx_n < RX_MAX) {
			rx_buf[rx_fill][rx_n++] = (uint16_t)(t - rx_last);
		}
		rx_last = t;
		rx_in_mark = !rx_in_mark;
		TIM_CCER(TIM4_BASE) ^= TIM_CCER_CC3P;   /* the other edge next */
		TIM_CCR1(TIM4_BASE) = (uint16_t)(t + rx_limit());
		TIM_SR(TIM4_BASE) = ~TIM_SR_CC1IF;
		TIM_DIER(TIM4_BASE) |= TIM_DIER_CC1IE;
	}
	if (TIM_SR(TIM4_BASE) & TIM_SR_CC1IF) {
		TIM_SR(TIM4_BASE) = ~TIM_SR_CC1IF;
		if (rx_active && (TIM_DIER(TIM4_BASE) & TIM_DIER_CC1IE))
			rx_end();
	}
}

/* ---- window watchdog (new images only) ---- */

static uint8_t wdg_on;

/* About 58 ms at PCLK1 36 MHz (4096 x 8 x 64 cycles). A page erase takes
 * up to 40 ms: slots.c kicks the watchdog before each one. */
static void wdg_start(void)
{
	RCC_APB1ENR |= RCC_APB1_WWDG;
	WWDG_CFR = (3u << 7) | 0x7Fu;  /* prescaler 8, no window */
	WWDG_CR = 0xFF;
	wdg_on = 1;
}

void hw_wdg_kick(void)
{
	if (wdg_on)
		WWDG_CR = 0xFF;
}

/* ---- reset and loader ---- */

static void wwdg_reset(void)
{
	volatile uint32_t n;

	irq_off();
	RCC_APB1ENR |= RCC_APB1_WWDG;
	/* Enable, counter 0x4F: reset in about 2 ms (15 ms with the
	 * prescaler of wdg_start). */
	WWDG_CR = 0xCF;
	/* Not delay_us: hw_reset clears the start of RAM (sysclk). */
	for (n = 0; n < 2000000u; n++)
		;
	SCB_AIRCR = 0x05FA0004u; /* still here: SYSRESETREQ */
	for (;;)
		;
}

void hw_enter_loader(void)
{
	/* As the stock firmware: "UPG\0" and 0xF0 at the start of RAM,
	 * then a reset through the window watchdog. */
	volatile uint8_t *ram = (volatile uint8_t *)0x20000000u;

	irq_off();
	ram[0] = 'U';
	ram[1] = 'P';
	ram[2] = 'G';
	ram[3] = 0;
	ram[4] = 0xF0;
	wwdg_reset();
}

void hw_reset(void)
{
	/* No old loader marker in RAM: a plain reset starts the app. */
	volatile uint32_t *ram = (volatile uint32_t *)0x20000000u;

	irq_off();
	ram[0] = 0;
	ram[1] = 0;
	wwdg_reset();
}

int hw_send(const uint8_t *b, int n)
{
	return link_send(b, n);
}

/* ---- main loop ---- */

int main(void)
{
	static struct packet pkt;
	static const uint8_t ready[] = { 0x02, 0x03, 0x18, 0x07, 0x09 };
	uint32_t last_led = 0, last_pulse = 0;
	int ready_sent = 0;

	clock_init();
	gpio_init();
	link_reset();
	proto_init(&pr, SCB_VTOR == SLOT_B ? 1 : 0);
	i2c_init();
	rx_init();
	/* SysTick lowest. No independent watchdog: if it ran on after a
	 * reset, it would break the upload of the stock image by the
	 * loader (IRPROG), which is the way back. */
	SCB_SHPR3 = (SCB_SHPR3 & 0x00FFFFFFu) | 0xF0000000u;
	if (!pr.confirmed)
		wdg_start();
	irq_on();

	for (;;) {
		uint32_t now = ms;

		hw_wdg_kick();
		if (!ready_sent && now >= 10) {
			link_send(ready, sizeof(ready));
			ready_sent = 1;
		}
		while (link_receive(&pkt))
			proto_packet(&pr, pkt.b, pkt.n, now);
		if (rx_ready) {
			irkeys_frame(&pr.keys, rx_buf[rx_fill ^ 1], rx_ready_n,
				     now, hw_send);
			rx_ready = 0;
		}
		proto_poll(&pr, now);
		if (pr.reset_req && link_idle())
			hw_reset();
		if (!pr.confirmed && now >= TRIAL_MS)
			hw_reset();
		if (link_poll()) {
			attention_pulse();
			last_pulse = now;
		} else if (link_tx_pending() &&
			   now - last_pulse >= ATTENTION_REPEAT_MS) {
			attention_pulse();
			last_pulse = now;
		}
		if (now - last_led >= 500) {
			/* BSRR/BRR: a read-modify-write of ODR could undo a
			 * port pin that the TIM2 interrupt changed. */
			pin_set(GPIOB_BASE, 5, !(GPIO_ODR(GPIOB_BASE) & (1u << 5)));
			last_led = now;
		}
	}
}

/* The compiler may call these for struct copies. */
void *memcpy(void *dst, const void *src, size_t n)
{
	uint8_t *d = dst;
	const uint8_t *s = src;

	while (n--)
		*d++ = *s++;
	return dst;
}

void *memset(void *dst, int c, size_t n)
{
	uint8_t *d = dst;

	while (n--)
		*d++ = (uint8_t)c;
	return dst;
}
