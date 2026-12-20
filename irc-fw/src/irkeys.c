// SPDX-License-Identifier: GPL-2.0-or-later
/* Key reports from decoded IR frames. See irkeys.h. */
#include "irkeys.h"

#define ID_IRC 0x02
#define T_REPORT 0x09
#define RAW_PER_PART 17

void irkeys_init(struct irkeys *k)
{
	k->enabled = 1;
	k->raw = 0;
	k->held = 0;
	k->raw_seq = 0;
}

static int is_stock_rc5(const struct ir_frame *f)
{
	return f->proto == IR_RC5 && f->command < 64;
}

int irkeys_report(const struct ir_frame *f, int repeat, uint8_t *out)
{
	int bytes, i, n;

	out[0] = ID_IRC;
	out[2] = T_REPORT;
	if (is_stock_rc5(f)) {
		uint8_t a = (uint8_t)f->address, c = (uint8_t)f->command;

		out[1] = 4;
		out[3] = 0x78;
		out[4] = (uint8_t)((a & 3) | ((a >> 2) << 3));
		out[5] = (uint8_t)((c & 3) | (((c >> 2) & 7) << 3) |
				   (((c >> 5) & 1) << 7));
		return 6;
	}
	bytes = (f->bits + 7) / 8;
	out[3] = 0x79;
	out[4] = f->proto;
	out[5] = (uint8_t)((repeat ? 1 : 0) | (f->toggle ? 2 : 0));
	out[6] = f->bits;
	out[7] = (uint8_t)(f->address >> 8);
	out[8] = (uint8_t)f->address;
	out[9] = (uint8_t)(f->command >> 8);
	out[10] = (uint8_t)f->command;
	n = 11;
	for (i = bytes - 1; i >= 0; i--)
		out[n++] = (uint8_t)(f->value >> (8 * i));
	out[1] = (uint8_t)(n - 2);
	return n;
}

static void send_release(irkeys_send_fn send)
{
	static const uint8_t release[] = { ID_IRC, 4, T_REPORT, 0, 0, 0 };

	send(release, sizeof(release));
}

static void send_raw(struct irkeys *k, const uint16_t *t, int n,
		     irkeys_send_fn send)
{
	uint8_t out[3 + 4 + 2 * RAW_PER_PART];
	int part = 0, i = 0;

	k->raw_seq++;
	do {
		int count = n - i < RAW_PER_PART ? n - i : RAW_PER_PART;
		int j, len = 7;

		out[0] = ID_IRC;
		out[2] = T_REPORT;
		out[3] = 0x7A;
		out[4] = k->raw_seq;
		out[5] = (uint8_t)part;
		out[6] = i + count >= n ? 1 : 0;
		for (j = 0; j < count; j++) {
			out[len++] = (uint8_t)(t[i + j] >> 8);
			out[len++] = (uint8_t)t[i + j];
		}
		out[1] = (uint8_t)(len - 2);
		send(out, len);
		i += count;
		part++;
	} while (i < n);
}

static int same_key(const struct ir_frame *a, const struct ir_frame *b)
{
	return a->proto == b->proto && a->address == b->address &&
	       a->command == b->command && a->toggle == b->toggle;
}

void irkeys_frame(struct irkeys *k, const uint16_t *t, int n, uint32_t now,
		  irkeys_send_fn send)
{
	struct ir_frame f;
	uint8_t out[32];

	if (k->raw && n > 0)
		send_raw(k, t, n, send);
	if (!ir_decode(t, n, &f))
		return;
	/* A repeat frame (NEC, JVC, the second Sharp frame) continues the
	 * held key of its protocol. */
	if (f.repeat && k->held && k->key.proto == f.proto &&
	    (f.proto == IR_NEC || same_key(&f, &k->key))) {
		k->last_frame_ms = now;
		if (k->enabled && now - k->last_report_ms >= IRKEYS_REPEAT_MS) {
			send(out, irkeys_report(&k->key, 1, out));
			k->last_report_ms = now;
		}
		return;
	}
	if (f.repeat && f.proto == IR_NEC)
		return; /* a repeat with no key held */
	if (k->held && same_key(&f, &k->key)) {
		k->last_frame_ms = now;
		if (k->enabled && now - k->last_report_ms >= IRKEYS_REPEAT_MS) {
			send(out, irkeys_report(&f, 1, out));
			k->last_report_ms = now;
		}
		return;
	}
	k->key = f;
	k->held = 1;
	k->last_frame_ms = now;
	k->last_report_ms = now;
	if (k->enabled)
		send(out, irkeys_report(&f, 0, out));
}

void irkeys_tick(struct irkeys *k, uint32_t now, irkeys_send_fn send)
{
	if (k->held && now - k->last_frame_ms >= IRKEYS_HOLD_MS) {
		k->held = 0;
		if (k->enabled)
			send_release(send);
	}
}
