// SPDX-License-Identifier: GPL-2.0-or-later
/* The packets of the OUT MCU. See proto.h. */
#include "proto.h"

#define ID_IRC 0x02
#define PORT_C3 0xC3

/* The OUT reloads the stock firmware unless the identify text has
 * exactly this version (OUT: major 1, minor 2456, build 42). */
static const char identify_text[] = "IRController [v1.2456.00042]";

void proto_init(struct proto *p, int slot)
{
	p->slot = (int8_t)slot;
	p->confirmed = (slot_info(slot, 0, 0) & SLOT_CONFIRMED) != 0;
	p->updating = 0;
	p->upd.active = 0;
	p->reset_req = 0;
	p->have_pending = 0;
	p->pending_stop = 0;
	p->serial_on = 0;
	p->seq.c = 0;
	p->mark_low = 0;
	irkeys_init(&p->keys);
}

static void send_identify(void)
{
	uint8_t out[5 + sizeof(identify_text)];
	int n = 5, i;

	out[0] = ID_IRC;
	out[2] = 0x05;
	out[3] = 0;
	out[4] = 0;
	for (i = 0; identify_text[i]; i++)
		out[n++] = (uint8_t)identify_text[i];
	out[1] = (uint8_t)(n - 2);
	hw_send(out, n);
}

static void send_c3_reply(uint8_t sub, const uint8_t *data, int len)
{
	uint8_t out[40];
	int n = 5, i;

	if (len > (int)sizeof(out) - 5)
		len = (int)sizeof(out) - 5;
	out[0] = ID_IRC;
	out[2] = 0x09;
	out[3] = 0x7F;
	out[4] = sub;
	for (i = 0; i < len; i++)
		out[n++] = data[i];
	out[1] = (uint8_t)(n - 2);
	hw_send(out, n);
}

static uint32_t le32(const uint8_t *b)
{
	return b[0] | (uint32_t)b[1] << 8 | (uint32_t)b[2] << 16 |
	       (uint32_t)b[3] << 24;
}

/* The update ended or failed: key reports as before. */
static void update_done(struct proto *p)
{
	if (p->updating)
		p->keys.enabled = p->keys_saved;
	p->updating = 0;
}

static void slot_status(struct proto *p)
{
	uint8_t r[9];
	uint16_t seq;
	int s;

	r[0] = (uint8_t)p->slot;
	for (s = 0; s < 2; s++) {
		r[1 + 4 * s] = (uint8_t)slot_info(s, &seq, &r[4 + 4 * s]);
		r[2 + 4 * s] = (uint8_t)seq;
		r[3 + 4 * s] = (uint8_t)(seq >> 8);
	}
	send_c3_reply(0x1A, r, sizeof(r));
}

#define UPDATE_IDLE_MS 5000

static void update_command(struct proto *p, const uint8_t *b, int n,
			   uint32_t now)
{
	uint8_t sub = b[4], r[3];
	int st;

	p->upd_ms = now;
	/* A reset (or rollback) is coming: no more flash changes. */
	if (p->reset_req && sub != 0x19) {
		p->upd.active = 0;
		update_done(p);
		r[0] = UPD_STATE;
		r[1] = r[2] = 0;
		send_c3_reply(sub, r, sub == 0x16 ? 3 : 1);
		return;
	}
	switch (sub) {
	case 0x15:
		/* No flash work while a code plays: the CPU stops then. */
		if (n < 17)
			st = UPD_LEN;
		else if (hw_tx_busy())
			st = UPD_STATE;
		else
			st = upd_begin(&p->upd, p->slot, le32(b + 5), le32(b + 9),
				       le32(b + 13));
		if (st != UPD_OK)
			update_done(p);
		if (st == UPD_OK && !p->updating) {
			/* No key reports: the OUT must not wait for a read
			 * while the flash stops the CPU. */
			p->keys_saved = p->keys.enabled;
			p->keys.enabled = 0;
			p->updating = 1;
		}
		break;
	case 0x16:
		st = n < 8 ? UPD_LEN :
			upd_data(&p->upd, b[5] | (uint32_t)b[6] << 8, b + 7, n - 7);
		if (st != UPD_OK && !p->upd.active)
			update_done(p);
		r[1] = (uint8_t)p->upd.next;
		r[2] = (uint8_t)(p->upd.next >> 8);
		r[0] = (uint8_t)st;
		send_c3_reply(sub, r, 3);
		return;
	case 0x17:
		st = upd_end(&p->upd, p->slot);
		update_done(p);
		break;
	default: /* 0x19 */
		st = slot_rollback(p->slot) ? UPD_OK : UPD_SLOT;
		if (st == UPD_OK)
			p->reset_req = 1;
		break;
	}
	r[0] = (uint8_t)st;
	send_c3_reply(sub, r, 1);
}

static void c3_command(struct proto *p, const uint8_t *b, int n,
		       uint32_t now)
{
	uint8_t sub = b[4];
	uint8_t arg = n > 5 ? b[5] : 0;
	int i;

	switch (sub) {
	case 0x11: {
		uint8_t text[sizeof(FW_INFO)];

		for (i = 0; FW_INFO[i]; i++)
			text[i] = (uint8_t)FW_INFO[i];
		send_c3_reply(sub, text, i);
		return;
	}
	case 0x12:
		p->mark_low = arg ? 1 : 0;
		send_c3_reply(sub, &p->mark_low, 1);
		return;
	case 0x13:
		p->keys.raw = arg ? 1 : 0;
		send_c3_reply(sub, &p->keys.raw, 1);
		return;
	case 0x14:
		p->keys.enabled = arg ? 1 : 0;
		send_c3_reply(sub, &p->keys.enabled, 1);
		return;
	case 0x15:
	case 0x16:
	case 0x17:
	case 0x19:
		update_command(p, b, n, now);
		return;
	case 0x18:
		p->reset_req = 1;
		send_c3_reply(sub, &p->reset_req, 0);
		return;
	case 0x1A:
		slot_status(p);
		return;
	default:
		return;
	}
}

/* Starts a code now when the port is idle. */
static void start(struct proto *p, const struct irtx_code *c, int stop)
{
	if (c != &p->active)
		p->active = *c;
	irtx_seq_start(&p->seq, &p->active);
	if (stop)
		p->seq.stop = 1;
	hw_tx_start(&p->seq, &p->active, p->mark_low);
}

static void ir_packet(struct proto *p, const uint8_t *b, int n, uint32_t now)
{
	uint8_t port = b[3], sub = b[4];

	if (port == PORT_C3) {
		c3_command(p, b, n, now);
		return;
	}
	switch (sub) {
	case 0x00: /* play */
		if (!irtx_parse_play(b, n, &p->pending))
			return;
		/* A code that repeats until stop ends for the new one. A code
		 * that is still in its least repeats plays to its end first. */
		if (hw_tx_busy()) {
			if (irtx_seq_endless(&p->seq))
				p->seq.stop = 1;
			p->have_pending = 1;
			p->pending_stop = 0;
		} else {
			start(p, &p->pending, 0);
		}
		return;
	case 0x01: /* stop */
		if (p->have_pending && p->pending.port == port)
			p->pending_stop = 1;
		else if (hw_tx_busy() && p->active.port == port)
			p->seq.stop = 1;
		return;
	case 0x03: /* 1-way serial */
		if (!irtx_parse_serial(b, n, &p->serial))
			return;
		p->serial_on = 1;
		if (hw_tx_busy() && irtx_seq_endless(&p->seq))
			p->seq.stop = 1;
		return;
	default:
		return; /* sub 4 (status) and others: nothing, as stock */
	}
}

void proto_packet(struct proto *p, const uint8_t *b, int n, uint32_t now)
{
	if (n < 3)
		return;
	/* A packet from the OUT: the link works, so a new image is good. If
	 * the write fails, the next packet tries again. */
	if (!p->confirmed)
		p->confirmed = (uint8_t)slot_confirm(p->slot);
	switch (b[2]) {
	case 0x03:
		if (n >= 4 && b[3] == 0x01)
			send_identify();
		return;
	case 0x04:
		/* Never answer 04 01: the OUT reads it as "loader ready" and
		 * starts to upload the stock image. */
		if (n >= 4 && b[3] == 0x04)
			hw_enter_loader();
		else if (n >= 4 && b[3] == 0x02)
			hw_reset();
		return;
	case 0x16:
		if (n >= 5)
			ir_packet(p, b, n, now);
		return;
	case 0x18:
		if (n >= 5 && b[3] == 0x07) {
			static const uint8_t alive[] = { ID_IRC, 3, 0x18, 0x07, 0x02 };

			if (b[4] == 0x01)
				hw_send(alive, sizeof(alive));
			else if (b[4] == 0x03)
				p->keys.enabled = 0;
			else if (b[4] == 0x04)
				p->keys.enabled = 1;
		}
		return;
	default:
		return;
	}
}

void proto_poll(struct proto *p, uint32_t now)
{
	/* The sender gave up: stop the update, key reports as before. */
	if (p->updating && now - p->upd_ms > UPDATE_IDLE_MS) {
		p->upd.active = 0;
		update_done(p);
	}
	if (!hw_tx_busy()) {
		if (p->have_pending) {
			p->have_pending = 0;
			start(p, &p->pending, p->pending_stop);
			p->pending_stop = 0;
		} else if (p->serial_on) {
			if (irtx_serial_pass(&p->serial, &p->active))
				start(p, &p->active, 0);
			else
				p->serial_on = 0;
		}
	}
	irkeys_tick(&p->keys, now, hw_send);
}
