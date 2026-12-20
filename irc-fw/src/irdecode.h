/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * Decoders for one IR frame: a list of mark and space times in
 * microseconds. The first time is a mark. The last space can be the
 * gap after the frame, or missing.
 *
 * The code is plain C with no hardware access, so the same file runs in
 * the IR controller and in the host tests.
 */
#ifndef IRDECODE_H
#define IRDECODE_H

#include <stdint.h>

enum ir_proto {
	IR_NONE = 0,
	IR_NEC = 1,       /* also extended NEC and NEC32 */
	IR_RC5 = 2,       /* also extended RC5 (command 64-127) */
	IR_RC6 = 3,       /* mode 0 */
	IR_SONY = 4,      /* SIRC 12, 15 and 20 bits */
	IR_SAMSUNG = 5,   /* Samsung32 */
	IR_JVC = 6,
	IR_SHARP = 7,
	IR_PANASONIC = 8, /* Kaseikyo 48 bits */
};

struct ir_frame {
	uint8_t proto;   /* enum ir_proto */
	uint8_t bits;    /* data bits in the frame */
	uint8_t repeat;  /* 1: a repeat frame of the last key (NEC, JVC) */
	uint8_t toggle;  /* RC5 and RC6 toggle bit */
	uint16_t address;
	uint16_t command;
	/* The data bits in send order: the first bit sent is the highest
	 * of the `bits` bits. For NEC this is the 32-bit value that
	 * IRremoteESP8266 and Tasmota show as "Data". */
	uint64_t value;
};

/* Decodes one frame. Returns 1 and fills *f when a protocol matches,
 * else 0 (f->proto = IR_NONE). */
int ir_decode(const uint16_t *t, int n, struct ir_frame *f);

const char *ir_proto_name(uint8_t proto);

#endif
