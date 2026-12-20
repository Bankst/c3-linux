/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * Key reports from decoded IR frames, without hardware access.
 *
 * As the stock firmware: a new key is reported at once, a held key again
 * at most every 480 ms, and a release 150 ms after the last frame. A
 * different key replaces the held one without a release.
 *
 * Reports (Cresnet type 0x09 from ID 0x02, forwarded to Linux as ID 0x13):
 *   78 AA CC                    standard RC5 key (the stock format)
 *   00 00 00                    release
 *   79 PP FL NB A1 A0 C1 C0 V.. any other key: protocol, flags (bit 0
 *                               repeat, bit 1 toggle), data bits,
 *                               address, command, the data bits in send
 *                               order (big endian)
 *   7A SQ PT FL t1 t0 ...       raw mode: the times of one frame in us
 *                               (u16 big endian), in parts of up to 17
 *                               times. SQ frame number, PT part, FL bit 0
 *                               last part
 */
#ifndef IRKEYS_H
#define IRKEYS_H

#include <stdint.h>

#include "irdecode.h"

#define IRKEYS_HOLD_MS 150
#define IRKEYS_REPEAT_MS 480

typedef int (*irkeys_send_fn)(const uint8_t *b, int n);

struct irkeys {
	uint8_t enabled;       /* reports on (the stock default) */
	uint8_t raw;           /* raw mode on */
	uint8_t held;
	uint8_t raw_seq;
	struct ir_frame key;
	uint32_t last_frame_ms;
	uint32_t last_report_ms;
};

void irkeys_init(struct irkeys *k);
/* One frame from the receiver: times in us, first a mark. */
void irkeys_frame(struct irkeys *k, const uint16_t *t, int n, uint32_t now,
		  irkeys_send_fn send);
/* Call often: sends the release when the hold time is over. */
void irkeys_tick(struct irkeys *k, uint32_t now, irkeys_send_fn send);

/* The report packet of a key. Returns its length. */
int irkeys_report(const struct ir_frame *f, int repeat, uint8_t *out);

#endif
