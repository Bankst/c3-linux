// SPDX-License-Identifier: GPL-2.0-or-later
/* The packet link to the OUT MCU. See link.h. */
#include "link.h"

/* Packets from the OUT: filled by the I2C interrupt. */
static struct packet rx[LINK_RX_SLOTS];
static volatile uint8_t rx_head, rx_tail;
static struct packet rx_cur;
static uint8_t rx_overflow;

/* Packets to the OUT: queued by the main loop. */
static struct {
	uint8_t n;
	uint8_t b[LINK_MAX];
} txq[LINK_TX_SLOTS];
static uint8_t txq_head, txq_tail;

/* The packet that the OUT can read now, and the next byte to give. */
static uint8_t out[LINK_MAX];
static volatile uint8_t out_len;  /* 0: nothing pending */
static volatile uint8_t out_pos;

void link_reset(void)
{
	rx_head = rx_tail = 0;
	txq_head = txq_tail = 0;
	out_len = out_pos = 0;
	rx_cur.n = 0;
}

void link_i2c_write_start(void)
{
	rx_cur.n = 0;
	rx_overflow = 0;
}

void link_i2c_write_byte(uint8_t b)
{
	if (rx_cur.n < LINK_RX_MAX)
		rx_cur.b[rx_cur.n++] = b;
	else
		rx_overflow = 1;
}

void link_i2c_write_end(void)
{
	uint8_t next = (uint8_t)((rx_head + 1) % LINK_RX_SLOTS);

	/* A packet is ID LEN TYPE ...: at least 3 bytes, LEN + 2 in all. */
	if (rx_overflow || rx_cur.n < 3 || rx_cur.n != rx_cur.b[1] + 2)
		return;
	if (next == rx_tail)
		return; /* full: drop */
	/* Copy only the bytes received: this runs in the interrupt. */
	{
		uint16_t i;

		for (i = 0; i < rx_cur.n; i++)
			rx[rx_head].b[i] = rx_cur.b[i];
		rx[rx_head].n = rx_cur.n;
	}
	rx_head = next;
}

uint8_t link_i2c_read_byte(void)
{
	if (out_pos < out_len)
		return out[out_pos++];
	if (out_len)
		out_pos++; /* the master reads past the end: count it */
	return 0x00;
}

void link_i2c_read_end(int unsent)
{
	if (!out_len)
		return;
	if (unsent > 0 && out_pos >= unsent)
		out_pos = (uint8_t)(out_pos - unsent);
	if (out_pos >= out_len) {
		out_len = 0; /* fully read: the next one may go */
		out_pos = 0;
	}
}

int link_receive(struct packet *p)
{
	if (rx_tail == rx_head)
		return 0;
	*p = rx[rx_tail];
	rx_tail = (uint8_t)((rx_tail + 1) % LINK_RX_SLOTS);
	return 1;
}

int link_send(const uint8_t *b, int n)
{
	uint8_t next = (uint8_t)((txq_head + 1) % LINK_TX_SLOTS);
	int i;

	if (n < 2 || n > LINK_MAX || next == txq_tail)
		return 0;
	for (i = 0; i < n; i++)
		txq[txq_head].b[i] = b[i];
	txq[txq_head].n = (uint8_t)n;
	txq_head = next;
	return 1;
}

int link_poll(void)
{
	int i;

	if (out_len || txq_tail == txq_head)
		return 0;
	for (i = 0; i < txq[txq_tail].n; i++)
		out[i] = txq[txq_tail].b[i];
	out_pos = 0;
	/* The interrupt reads out[] once out_len is set: write it last. */
	__asm__ volatile("" ::: "memory");
	out_len = txq[txq_tail].n;
	txq_tail = (uint8_t)((txq_tail + 1) % LINK_TX_SLOTS);
	return 1;
}

int link_tx_pending(void)
{
	return out_len != 0;
}

int link_idle(void)
{
	return out_len == 0 && txq_tail == txq_head;
}
