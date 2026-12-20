/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * IR transmit without hardware access: turns the type 0x16 packets of
 * the OUT (play, 1-way serial) into a list of mark and space steps, and
 * gives the steps one by one to the timer interrupt.
 *
 * Play packet: ID LEN 16 PORT 00 X1 X2 CC HH RR NT table... index...
 *   CC  time base f = 4 MHz / CC (modulated for CC >= 0x30)
 *   HH  header pairs (played once), RR repeat pairs (until stop)
 *   NT  low nibble: table size, high nibble: least repeats (0 means 4)
 *   table: u16 big endian durations in time base cycles
 *   index: one byte per pair: high nibble mark, low nibble space
 * Serial packet: ID LEN 16 PORT 03 SH SL PC data...
 */
#ifndef IRTX_H
#define IRTX_H

#include <stdint.h>

#define IRTX_MAX_STEPS 512
#define IRTX_SERIAL_PASS 40  /* bytes per serial pass */

struct irtx_code {
	uint8_t port;
	uint8_t modulated;     /* 1: carrier, 0: baseband */
	uint8_t min_repeat;
	uint32_t base_hz;      /* carrier or time base */
	uint16_t header;       /* steps played once */
	uint16_t repeat;       /* steps of the repeat part (0: none) */
	uint16_t steps[IRTX_MAX_STEPS];
};

/* Returns 1 and fills c for a valid play packet. */
int irtx_parse_play(const uint8_t *p, int n, struct irtx_code *c);

/* 1-way serial: the data and the settings of a serial packet. */
struct irtx_serial {
	uint8_t port;
	uint8_t sl;            /* comspec low byte */
	uint16_t len;
	uint16_t sent;         /* bytes already given to passes */
	uint8_t data[256];
};

int irtx_parse_serial(const uint8_t *p, int n, struct irtx_serial *s);
/* Builds the next pass of up to 40 bytes. Returns 0 when all are sent. */
int irtx_serial_pass(struct irtx_serial *s, struct irtx_code *c);

/* The step sequence of one code. */
struct irtx_seq {
	const struct irtx_code *c;
	uint16_t i;
	uint8_t in_repeat;
	uint8_t reps;          /* repeat frames done */
	volatile uint8_t stop;
};

void irtx_seq_start(struct irtx_seq *s, const struct irtx_code *c);
/* The next duration, or 0 at the end of the code. */
uint16_t irtx_seq_next(struct irtx_seq *s);
/* Repeats until stop: past the least repeats, and no stop asked. */
int irtx_seq_endless(const struct irtx_seq *s);

#endif
