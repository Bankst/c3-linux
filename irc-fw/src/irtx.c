// SPDX-License-Identifier: GPL-2.0-or-later
/* IR transmit steps. See irtx.h. */
#include "irtx.h"

/* Carrier codes below 0x30 that are modulated (high carriers, for
 * example Bang & Olufsen at 455 kHz). */
static uint32_t special_carrier(uint8_t cc)
{
	switch (cc) {
	case 0x04: return 1120000;
	case 0x05: return 1000000;
	case 0x09: return 455000;
	case 0x0B: return 366000;
	case 0x0C: return 336000;
	default: return 0;
	}
}

static void set_time_base(struct irtx_code *c, uint8_t cc)
{
	uint32_t special = special_carrier(cc);

	if (special) {
		c->base_hz = special;
		c->modulated = 1;
	} else if (cc == 0) {
		c->base_hz = 2000000;
		c->modulated = 0;
	} else {
		c->base_hz = (4000000u + cc / 2) / cc;
		c->modulated = cc >= 0x30;
	}
	if (c->base_hz > 2000000)
		c->base_hz = 2000000;
}

int irtx_parse_play(const uint8_t *p, int n, struct irtx_code *c)
{
	uint16_t table[16];
	int entries, pairs, i;
	const uint8_t *index;

	if (n < 11 || p[2] != 0x16 || p[4] != 0x00)
		return 0;
	entries = p[10] & 0x0F;
	pairs = p[8] + p[9];
	if (pairs == 0 || pairs * 2 > IRTX_MAX_STEPS)
		return 0;
	if (n < 11 + 2 * entries + pairs)
		return 0;
	for (i = 0; i < entries; i++)
		table[i] = (uint16_t)(p[11 + 2 * i] << 8 | p[12 + 2 * i]);
	index = p + 11 + 2 * entries;

	c->port = p[3];
	set_time_base(c, p[7]);
	c->min_repeat = (uint8_t)(p[10] >> 4);
	if (c->min_repeat == 0)
		c->min_repeat = 4;
	c->header = (uint16_t)(2 * p[8]);
	c->repeat = (uint16_t)(2 * p[9]);
	for (i = 0; i < pairs; i++) {
		int mark = index[i] >> 4, space = index[i] & 0x0F;

		c->steps[2 * i] = mark < entries ? table[mark] : 0;
		c->steps[2 * i + 1] = space < entries ? table[space] : 0;
	}
	/* A duration of 0 ends the code there: what comes before it plays
	 * once, nothing repeats. */
	for (i = 0; i < 2 * pairs; i++) {
		if (c->steps[i] == 0) {
			c->header = (uint16_t)(i & ~1);
			c->repeat = 0;
			break;
		}
	}
	return c->header + c->repeat > 0;
}

/* 1-way serial: the bit time in time base ticks, the time base, and the
 * idle bits after each byte, by baud index (SL bits 0-2 and 7). */
static const uint16_t serial_ticks[16] = {
	66, 33, 1666, 833, 416, 208, 104, 52,
	1111, 555, 277, 139, 71, 35, 17, 9,
};
static const uint8_t serial_idle[16] = {
	25, 25, 25, 25, 25, 50, 100, 100,
	25, 25, 25, 100, 100, 100, 100, 200,
};

int irtx_parse_serial(const uint8_t *p, int n, struct irtx_serial *s)
{
	int i;

	if (n < 9 || p[2] != 0x16 || p[4] != 0x03)
		return 0;
	s->port = p[3];
	s->sl = p[6];
	s->len = (uint16_t)(n - 8);
	if (s->len > sizeof(s->data))
		s->len = sizeof(s->data);
	for (i = 0; i < s->len; i++)
		s->data[i] = p[8 + i];
	s->sent = 0;
	return 1;
}

/* Adds `count` bits of `level` to the run list (level 0 = mark). */
static int add_bits(struct irtx_code *c, int *runs, int *level,
		    int bit_level, uint32_t ticks)
{
	if (*runs > 0 && *level == bit_level) {
		uint32_t sum = c->steps[*runs - 1] + ticks;

		if (sum > 0xFFFF)
			return 0;
		c->steps[*runs - 1] = (uint16_t)sum;
		return 1;
	}
	if (*runs >= IRTX_MAX_STEPS || ticks > 0xFFFF)
		return 0;
	c->steps[(*runs)++] = (uint16_t)ticks;
	*level = bit_level;
	return 1;
}

int irtx_serial_pass(struct irtx_serial *s, struct irtx_code *c)
{
	int baud = (s->sl & 7) | ((s->sl >> 4) & 8);
	int parity = (s->sl >> 3) & 3;  /* none, even, 1, odd */
	int data_bits = (s->sl & 0x20) ? 8 : 7;
	int stop_bits = (s->sl & 0x40) ? 2 : 1;
	uint32_t t = serial_ticks[baud];
	int runs = 0, level = -1;
	int end, k;

	if (s->sent >= s->len)
		return 0;
	end = s->sent + IRTX_SERIAL_PASS;
	if (end > s->len)
		end = s->len;
	c->port = s->port;
	c->modulated = 0;
	c->base_hz = baud <= 1 ? 20000 : 2000000;
	c->min_repeat = 1;
	for (k = s->sent; k < end; k++) {
		uint8_t byte = s->data[k];
		int ones = 0, b;
		uint32_t start = t;

		/* At 115200 baud the first start bit of a pass is longer. */
		if (k == s->sent && baud == 14)
			start += 6;
		if (!add_bits(c, &runs, &level, 0, start))
			return 0;
		for (b = 0; b < data_bits; b++) {
			int bit = (byte >> b) & 1;

			if (!add_bits(c, &runs, &level, bit, t))
				return 0;
		}
		for (b = 0; b < 8; b++)
			ones += (byte >> b) & 1;
		if (parity) {
			int bit = parity == 1 ? (ones & 1) :
				  parity == 2 ? 1 : !(ones & 1);

			if (!add_bits(c, &runs, &level, bit, t))
				return 0;
		}
		if (!add_bits(c, &runs, &level, 1,
			      t * (uint32_t)(stop_bits + serial_idle[baud])))
			return 0;
	}
	s->sent = (uint16_t)end;
	c->header = (uint16_t)runs; /* starts with a mark, ends idle: even */
	c->repeat = 0;
	return 1;
}

void irtx_seq_start(struct irtx_seq *s, const struct irtx_code *c)
{
	s->c = c;
	s->i = 0;
	s->in_repeat = 0;
	s->reps = 0;
	s->stop = 0;
}

uint16_t irtx_seq_next(struct irtx_seq *s)
{
	const struct irtx_code *c = s->c;

	if (!s->in_repeat) {
		if (s->i < c->header)
			return c->steps[s->i++];
		if (c->repeat == 0)
			return 0;
		s->in_repeat = 1;
		s->i = 0;
	}
	if (s->i >= c->repeat) {
		/* A repeat frame is done. Go on until the least repeats are
		 * done and a stop came. */
		if (s->reps < 255)
			s->reps++;
		if (s->reps >= c->min_repeat && s->stop)
			return 0;
		s->i = 0;
	}
	return c->steps[c->header + s->i++];
}

int irtx_seq_endless(const struct irtx_seq *s)
{
	return s->c && s->c->repeat && s->in_repeat &&
	       s->reps >= s->c->min_repeat && !s->stop;
}
