// SPDX-License-Identifier: GPL-2.0-or-later
/* The packets of the OUT MCU. See proto.h. */
#include "proto.h"

#define ID_IRC 0x02
#define PORT_C3 0xC3

/* The OUT reloads the stock firmware unless the identify text has
 * exactly this version (OUT: major 1, minor 2456, build 42). */
static const char identify_text[] = "IRController [v1.2456.00042]";

void proto_init(struct proto *p)
{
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

static void c3_command(struct proto *p, const uint8_t *b, int n)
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

static void ir_packet(struct proto *p, const uint8_t *b, int n)
{
	uint8_t port = b[3], sub = b[4];

	if (port == PORT_C3) {
		c3_command(p, b, n);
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
	(void)now;
	if (n < 3)
		return;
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
			ir_packet(p, b, n);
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
