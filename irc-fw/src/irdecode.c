// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * IR frame decoders. See irdecode.h.
 *
 * Two kinds of protocol:
 * - pulse distance (NEC, Samsung, JVC, Panasonic, Sharp): each bit is a
 *   short mark, and the length of the space after it gives the bit.
 *   Sony is pulse width: the length of the mark gives the bit.
 * - bi-phase (RC5, RC6): each bit is two half-bits of equal length, one
 *   mark and one space. The order gives the bit.
 *
 * IR receiver modules make marks longer and spaces shorter by up to
 * about 150 us, so the limits are wide.
 */
#include "irdecode.h"

#include <stddef.h>

/* Between the header space of Sony (600 us) and of RC6 (889 us). */
#define RC6_SONY_SPLIT 745

/* Is v near the nominal time nom? */
static int near(uint16_t v, uint16_t nom)
{
	uint32_t tol = nom / 4 + 150;

	return (uint32_t)v + tol >= nom && v <= nom + tol;
}

static uint8_t rev8(uint8_t b)
{
	b = (uint8_t)((b & 0xF0) >> 4 | (b & 0x0F) << 4);
	b = (uint8_t)((b & 0xCC) >> 2 | (b & 0x33) << 2);
	b = (uint8_t)((b & 0xAA) >> 1 | (b & 0x55) << 1);
	return b;
}

/* The byte k of the send order (byte 0 = the first 8 bits sent), with
 * its bits in the usual LSB-first meaning. */
static uint8_t byte_lsb(uint64_t value, int bits, int k)
{
	return rev8((uint8_t)(value >> (bits - 8 * (k + 1))));
}

/* After the stop mark at index `stop`, only the gap may follow. */
static int ends_at(int n, int stop)
{
	return n > stop && n - (stop + 1) <= 1;
}

struct pulse_distance {
	uint16_t head_mark;  /* 0: no header */
	uint16_t head_space;
	uint16_t mark;
	uint16_t space0;
	uint16_t space1;
	uint8_t bits;
};

/* Reads the bits of a pulse distance frame and checks the stop mark and
 * the end of the frame. Returns 1 and the bits in send order. */
static int read_pulse_distance(const uint16_t *t, int n,
			       const struct pulse_distance *p,
			       uint64_t *value)
{
	int i = 0;
	int b;
	uint64_t v = 0;
	uint16_t middle = (uint16_t)((p->space0 + p->space1) / 2);

	if (p->head_mark) {
		if (n < 2 || !near(t[0], p->head_mark) ||
		    !near(t[1], p->head_space))
			return 0;
		i = 2;
	}
	if (n < i + 2 * p->bits + 1)
		return 0;
	for (b = 0; b < p->bits; b++, i += 2) {
		uint16_t space = t[i + 1];

		if (!near(t[i], p->mark))
			return 0;
		if (!near(space, p->space0) && !near(space, p->space1))
			return 0;
		v = v << 1 | (space > middle);
	}
	if (!near(t[i], p->mark) || !ends_at(n, i))
		return 0;
	*value = v;
	return 1;
}

static int nec(const uint16_t *t, int n, struct ir_frame *f)
{
	static const struct pulse_distance p = {
		9000, 4500, 560, 560, 1690, 32
	};
	uint8_t a, na, c, nc;

	/* The repeat frame: 9 ms mark, 2.25 ms space, stop mark. */
	if (n >= 3 && n <= 4 && near(t[0], 9000) && near(t[1], 2250) &&
	    near(t[2], 560)) {
		f->proto = IR_NEC;
		f->repeat = 1;
		return 1;
	}
	if (!read_pulse_distance(t, n, &p, &f->value))
		return 0;
	a = byte_lsb(f->value, 32, 0);
	na = byte_lsb(f->value, 32, 1);
	c = byte_lsb(f->value, 32, 2);
	nc = byte_lsb(f->value, 32, 3);
	f->proto = IR_NEC;
	f->bits = 32;
	/* Standard NEC sends the address and the command each with its
	 * inverse. Extended NEC uses both address bytes as one 16-bit
	 * address. */
	f->address = (uint8_t)(a ^ na) == 0xFF ? a : (uint16_t)(na << 8 | a);
	f->command = (uint8_t)(c ^ nc) == 0xFF ? c : (uint16_t)(nc << 8 | c);
	return 1;
}

static int samsung(const uint16_t *t, int n, struct ir_frame *f)
{
	static const struct pulse_distance p = {
		4500, 4500, 560, 560, 1690, 32
	};

	if (!read_pulse_distance(t, n, &p, &f->value))
		return 0;
	f->proto = IR_SAMSUNG;
	f->bits = 32;
	f->address = byte_lsb(f->value, 32, 0);
	f->command = byte_lsb(f->value, 32, 2);
	return 1;
}

static int jvc(const uint16_t *t, int n, struct ir_frame *f)
{
	static const struct pulse_distance head = {
		8400, 4200, 526, 526, 1574, 16
	};
	static const struct pulse_distance bare = {
		0, 0, 526, 526, 1574, 16
	};

	if (read_pulse_distance(t, n, &head, &f->value)) {
		f->repeat = 0;
	} else if (read_pulse_distance(t, n, &bare, &f->value)) {
		f->repeat = 1; /* JVC repeats the frame without its header */
	} else {
		return 0;
	}
	f->proto = IR_JVC;
	f->bits = 16;
	f->address = byte_lsb(f->value, 16, 0);
	f->command = byte_lsb(f->value, 16, 1);
	return 1;
}

static int panasonic(const uint16_t *t, int n, struct ir_frame *f)
{
	static const struct pulse_distance p = {
		3456, 1728, 432, 432, 1296, 48
	};

	if (!read_pulse_distance(t, n, &p, &f->value))
		return 0;
	f->proto = IR_PANASONIC;
	f->bits = 48;
	/* Bytes 0-1: the vendor code. Byte 4: the command of most
	 * Panasonic devices. */
	f->address = (uint16_t)(byte_lsb(f->value, 48, 1) << 8 |
				byte_lsb(f->value, 48, 0));
	f->command = byte_lsb(f->value, 48, 4);
	return 1;
}

static int sharp(const uint16_t *t, int n, struct ir_frame *f)
{
	static const struct pulse_distance p = {
		0, 0, 320, 680, 1680, 15
	};
	uint16_t lsb = 0;
	int i;
	int expansion, check;

	if (!read_pulse_distance(t, n, &p, &f->value))
		return 0;
	for (i = 0; i < 15; i++)
		lsb |= (uint16_t)(((f->value >> (14 - i)) & 1) << i);
	expansion = (lsb >> 13) & 1;
	check = (lsb >> 14) & 1;
	if (expansion == check)
		return 0;
	f->proto = IR_SHARP;
	f->bits = 15;
	f->address = lsb & 0x1F;
	f->command = (lsb >> 5) & 0xFF;
	/* Sharp sends each key twice: the second frame has the command
	 * inverted and the check bit set. */
	if (check) {
		f->command = (uint8_t)~f->command;
		f->repeat = 1;
	}
	return 1;
}

static int sony(const uint16_t *t, int n, struct ir_frame *f)
{
	int bits = 0;
	int i;
	uint32_t word = 0;
	uint64_t v = 0;

	/* The header space is 600 us. The RC6 leader space (889 us) is
	 * also near, so split them at the middle. */
	if (n < 4 || !near(t[0], 2400) || !near(t[1], 600) ||
	    t[1] > RC6_SONY_SPLIT)
		return 0;
	/* Each bit is a mark of 1200 us (1) or 600 us (0) and a space of
	 * 600 us. The space of the last bit is the gap to the next frame. */
	for (i = 2; i < n; i += 2) {
		int one;

		if (near(t[i], 1200))
			one = 1;
		else if (near(t[i], 600))
			one = 0;
		else
			return 0;
		if (bits >= 20)
			return 0;
		word |= (uint32_t)one << bits;
		v = v << 1 | (uint64_t)one;
		bits++;
		if (i + 1 >= n)
			break;
		if (!near(t[i + 1], 600)) {
			if (i + 2 != n)
				return 0; /* a long space inside the frame */
			break;
		}
	}
	if (bits != 12 && bits != 15 && bits != 20)
		return 0;
	f->proto = IR_SONY;
	f->bits = (uint8_t)bits;
	f->value = v;
	f->command = word & 0x7F;
	f->address = (uint16_t)(word >> 7);
	return 1;
}

/*
 * Bi-phase: turns the times from index `start` into a list of levels,
 * one per unit of `unit` us (1 = mark). The first time is a mark. A
 * space that is the last time, or longer than any data space, ends the
 * frame: spaces are added up to `want` units. Returns the number of
 * levels, or -1.
 */
static int levels(const uint16_t *t, int n, int start, uint16_t unit,
		  int max_units, uint8_t *lv, int want)
{
	int count = 0;
	int i;

	for (i = start; i < n; i++) {
		int mark = (i - start) % 2 == 0;
		int k = (t[i] + unit / 2) / unit;
		int err = t[i] - k * unit;

		if (!mark && (i == n - 1 || k > max_units)) {
			while (count < want)
				lv[count++] = 0;
			return count;
		}
		if (err < 0)
			err = -err;
		if (k < 1 || k > max_units || err > unit * 2 / 5)
			return -1;
		while (k-- > 0) {
			if (count >= want)
				return -1;
			lv[count++] = (uint8_t)mark;
		}
	}
	while (count < want)
		lv[count++] = 0;
	return count;
}

static int rc5(const uint16_t *t, int n, struct ir_frame *f)
{
	uint8_t lv[28];
	uint16_t v = 0;
	int i;

	/* The frame starts with the mark half of S1 (a 1 is space, mark). */
	lv[0] = 0;
	if (n < 2 || levels(t, n, 0, 889, 2, lv + 1, 27) != 27)
		return 0;
	for (i = 0; i < 28; i += 2) {
		if (lv[i] == lv[i + 1])
			return 0;
		v = (uint16_t)(v << 1 | lv[i + 1]);
	}
	if (!(v & 0x2000))
		return 0;
	f->proto = IR_RC5;
	f->bits = 14;
	f->value = v;
	f->toggle = (v >> 11) & 1;
	f->address = (v >> 6) & 0x1F;
	/* S2 is the inverse of command bit 6 (extended RC5). */
	f->command = (uint16_t)((v & 0x3F) | (((v >> 12) & 1) ? 0 : 0x40));
	return 1;
}

static int rc6(const uint16_t *t, int n, struct ir_frame *f)
{
	/* After the leader: start bit (2 units), mode (6), trailer (4),
	 * 16 data bits (32). A 1 is mark, space. */
	uint8_t lv[44];
	uint32_t v = 0;
	int i;

	if (n < 4 || !near(t[0], 2666) || !near(t[1], 889) ||
	    t[1] <= RC6_SONY_SPLIT)
		return 0;
	if (levels(t, n, 2, 444, 3, lv, 44) != 44)
		return 0;
	if (!(lv[0] == 1 && lv[1] == 0))
		return 0;
	for (i = 2; i < 8; i += 2) {
		if (lv[i] == lv[i + 1] || lv[i] != 0)
			return 0; /* only mode 0 */
	}
	if (lv[8] != lv[9] || lv[10] != lv[11] || lv[8] == lv[10])
		return 0;
	for (i = 12; i < 44; i += 2) {
		if (lv[i] == lv[i + 1])
			return 0;
		v = v << 1 | lv[i];
	}
	f->proto = IR_RC6;
	f->bits = 16;
	f->value = v;
	f->toggle = lv[8];
	f->address = (v >> 8) & 0xFF;
	f->command = v & 0xFF;
	return 1;
}

int ir_decode(const uint16_t *t, int n, struct ir_frame *f)
{
	static int (*const decoders[])(const uint16_t *, int,
				       struct ir_frame *) = {
		nec, samsung, panasonic, jvc, sony, sharp, rc5, rc6,
	};
	size_t i;

	for (i = 0; i < sizeof(decoders) / sizeof(decoders[0]); i++) {
		struct ir_frame r = { 0 };

		if (decoders[i](t, n, &r)) {
			*f = r;
			return 1;
		}
	}
	f->proto = IR_NONE;
	return 0;
}

const char *ir_proto_name(uint8_t proto)
{
	static const char *const names[] = {
		"none", "nec", "rc5", "rc6", "sony", "samsung", "jvc",
		"sharp", "panasonic",
	};

	return proto < sizeof(names) / sizeof(names[0]) ? names[proto] : "?";
}
