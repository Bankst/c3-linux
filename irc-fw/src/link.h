/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The packet link to the OUT MCU, without hardware access.
 *
 * The OUT writes one Cresnet packet per I2C write: ID LEN TYPE payload.
 * To send, the IRC pulses its attention line. The OUT then reads twice:
 * 2 bytes (ID LEN), then LEN bytes. A read with nothing pending gives
 * 0x00. The I2C interrupt code calls the link_i2c_* functions, the main
 * loop calls the others.
 */
#ifndef LINK_H
#define LINK_H

#include <stdint.h>

#define LINK_MAX 42        /* the OUT reads at most 2 + 40 bytes */
#define LINK_RX_MAX 258    /* longest packet from the OUT (LEN 0xFF + 2) */
#define LINK_TX_SLOTS 12
#define LINK_RX_SLOTS 4

struct packet {
	uint16_t n;
	uint8_t b[LINK_RX_MAX];
};

/* I2C interrupt side */
void link_i2c_write_start(void);
void link_i2c_write_byte(uint8_t b);
void link_i2c_write_end(void);
uint8_t link_i2c_read_byte(void);
/* The master ended a read. `unsent` bytes were loaded but not sent. */
void link_i2c_read_end(int unsent);

/* Main loop side */
int link_receive(struct packet *p);       /* 1 if a packet came */
int link_send(const uint8_t *b, int n);   /* 0 if the queue is full */
/* Moves the next queued packet to the I2C side. Returns 1 when the
 * caller must pulse the attention line. */
int link_poll(void);
int link_tx_pending(void);
/* Nothing queued and nothing waiting for a read. */
int link_idle(void);

void link_reset(void);

#endif
